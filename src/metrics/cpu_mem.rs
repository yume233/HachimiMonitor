use crate::metrics::model::ProcessInfo;
use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows::core::PCWSTR;

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_base_mhz() -> f32 {
    unsafe {
        let subkey: Vec<u16> = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\0"
            .encode_utf16()
            .collect();
        let val_name: Vec<u16> = "~MHz\0".encode_utf16().collect();
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return 0.0;
        }
        let mut mhz: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            Some(&mut mhz as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok { mhz as f32 } else { 0.0 }
    }
}

pub struct CpuMemCollector {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    initialized: bool,
    base_mhz: f32,
    pdh_query: Option<PDH_HQUERY>,
    pdh_perf_counter: Option<PDH_HCOUNTER>,
}

impl CpuMemCollector {
    pub fn new() -> Self {
        let base_mhz = read_cpu_base_mhz();
        let mut pdh_query = None;
        let mut pdh_perf_counter = None;

        unsafe {
            let mut q = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut q) == 0 {
                let path: Vec<u16> = "\\Processor Information(_Total)\\% Processor Performance\0"
                    .encode_utf16()
                    .collect();
                let mut c = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(q, PCWSTR(path.as_ptr()), 0, &mut c) == 0 {
                    let _ = PdhCollectQueryData(q);
                    pdh_query = Some(q);
                    pdh_perf_counter = Some(c);
                } else {
                    let _ = PdhCloseQuery(q);
                }
            }
        }

        let mut collector = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            initialized: false,
            base_mhz,
            pdh_query,
            pdh_perf_counter,
        };
        // Prime initial CPU counters
        let _ = collector.sample_cpu_usage();
        collector
    }

    pub fn sample_cpu_usage(&mut self) -> f32 {
        unsafe {
            let mut idle = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_err() {
                return 0.0;
            }
            let cur_idle = filetime_to_u64(idle);
            let cur_kernel = filetime_to_u64(kernel);
            let cur_user = filetime_to_u64(user);

            if !self.initialized {
                self.prev_idle = cur_idle;
                self.prev_kernel = cur_kernel;
                self.prev_user = cur_user;
                self.initialized = true;
                return 0.0;
            }

            let idle_diff = cur_idle.saturating_sub(self.prev_idle);
            let kernel_diff = cur_kernel.saturating_sub(self.prev_kernel);
            let user_diff = cur_user.saturating_sub(self.prev_user);

            self.prev_idle = cur_idle;
            self.prev_kernel = cur_kernel;
            self.prev_user = cur_user;

            let total = kernel_diff.saturating_add(user_diff);
            if total == 0 {
                return 0.0;
            }
            let busy = total.saturating_sub(idle_diff);
            ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
        }
    }

    pub fn sample_cpu_freq_ghz(&self) -> Option<f32> {
        let (query, counter) = (self.pdh_query?, self.pdh_perf_counter?);
        if self.base_mhz <= 0.0 {
            return None;
        }
        unsafe {
            if PdhCollectQueryData(query) != 0 {
                return None;
            }
            let mut val = PDH_FMT_COUNTERVALUE::default();
            if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut val) == 0 {
                let pct = val.Anonymous.doubleValue;
                if pct > 0.0 {
                    return Some((self.base_mhz as f64 * (pct / 100.0) / 1000.0) as f32);
                }
            }
        }
        None
    }

    pub fn sample_memory(&self) -> (f32, f32, f32) {
        unsafe {
            let mut st = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut st).is_err() {
                return (0.0, 0.0, 0.0);
            }
            let total_gb = st.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let avail_gb = st.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gb = (total_gb - avail_gb).max(0.0);
            let pct = if total_gb > 0.0 {
                ((used_gb / total_gb) * 100.0) as f32
            } else {
                st.dwMemoryLoad as f32
            };
            (pct.clamp(0.0, 100.0), used_gb as f32, total_gb as f32)
        }
    }
}

impl Drop for CpuMemCollector {
    fn drop(&mut self) {
        if let Some(q) = self.pdh_query {
            unsafe {
                let _ = PdhCloseQuery(q);
            }
        }
    }
}

/// On-demand top memory processes (only called when hover popover is visible).
pub fn collect_top_processes(limit: usize) -> Vec<ProcessInfo> {
    let mut list = Vec::with_capacity(64);
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return list;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 {
                    if let Ok(proc_handle) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                        false,
                        pid,
                    ) {
                        let mut pmc = PROCESS_MEMORY_COUNTERS {
                            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            ..Default::default()
                        };
                        if GetProcessMemoryInfo(
                            proc_handle,
                            &mut pmc,
                            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                        )
                        .is_ok()
                        {
                            let len = entry
                                .szExeFile
                                .iter()
                                .position(|&c| c == 0)
                                .unwrap_or(entry.szExeFile.len());
                            let name = OsString::from_wide(&entry.szExeFile[..len])
                                .to_string_lossy()
                                .into_owned();
                            let mem_mb = pmc.WorkingSetSize as f32 / (1024.0 * 1024.0);
                            if mem_mb >= 10.0 {
                                list.push(ProcessInfo { pid, name, mem_mb });
                            }
                        }
                        let _ = CloseHandle(proc_handle);
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    list.sort_by(|a, b| {
        b.mem_mb
            .partial_cmp(&a.mem_mb)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    list.truncate(limit);
    list
}

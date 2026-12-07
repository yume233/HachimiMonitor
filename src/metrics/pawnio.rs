//! Native Rust client for the signed `PawnIO` kernel driver (`PawnIOLib.dll`).
//! Embeds official `PawnIO_setup.exe`, `RyzenSMU.bin` (AMD Zen 1–5), and `IntelMSR.bin` (Intel Core)
//! so HachimiMonitor can install PawnIO in one click and read CPU temperature directly.

use libloading::Library;
use std::ffi::{CString, c_char, c_void};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

const PAWNIO_SETUP_EXE: &[u8] = include_bytes!("../../assets/pawnio/PawnIO_setup.exe");
const RYZEN_SMU_BLOB: &[u8] = include_bytes!("../../assets/pawnio/RyzenSMU.bin");
const AMD_FAMILY17_BLOB: &[u8] = include_bytes!("../../assets/pawnio/AMDFamily17.bin");
const INTEL_MSR_BLOB: &[u8] = include_bytes!("../../assets/pawnio/IntelMSR.bin");

const AMD_THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const AMD_MSR_RAPL_POWER_UNIT: u64 = 0xC001_0299;
const AMD_MSR_PKG_ENERGY_STAT: u64 = 0xC001_029B;
const INTEL_MSR_TEMP_TARGET: u64 = 0x01A2;
const INTEL_MSR_PKG_THERM_STATUS: u64 = 0x01B1;
const INTEL_MSR_CORE_THERM_STATUS: u64 = 0x019C;
const INTEL_MSR_RAPL_POWER_UNIT: u64 = 0x0606;
const INTEL_MSR_PKG_ENERGY_STAT: u64 = 0x0611;

type HResult = i32;
type PawnHandle = *mut c_void;

type FnOpen = unsafe extern "C" fn(*mut PawnHandle) -> HResult;
type FnLoad = unsafe extern "C" fn(PawnHandle, *const u8, usize) -> HResult;
type FnExecute = unsafe extern "C" fn(
    PawnHandle,
    *const c_char,
    *const u64,
    usize,
    *mut u64,
    usize,
    *mut usize,
) -> HResult;
type FnClose = unsafe extern "C" fn(PawnHandle) -> HResult;

/// Relaunches the current executable with UAC elevation (`runas`).
pub fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    unsafe {
        let op: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = exe
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let _ = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

/// Extracts the embedded official `PawnIO_setup.exe` to `%TEMP%` and launches it elevated.
pub fn launch_embedded_pawnio_installer() -> Result<(), String> {
    let path = std::env::temp_dir().join("HachimiMonitor_PawnIO_setup.exe");
    std::fs::write(&path, PAWNIO_SETUP_EXE)
        .map_err(|e| format!("write embedded PawnIO_setup.exe failed: {e}"))?;

    unsafe {
        let op: Vec<u16> = "runas\0".encode_utf16().collect();
        let file: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let _ = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CpuVendor {
    Amd,
    Intel,
    Other,
}

fn detect_cpu_vendor() -> CpuVendor {
    #[cfg(target_arch = "x86_64")]
    {
        let res = std::arch::x86_64::__cpuid(0);
        let mut bytes = [0u8; 12];
        bytes[0..4].copy_from_slice(&res.ebx.to_le_bytes());
        bytes[4..8].copy_from_slice(&res.edx.to_le_bytes());
        bytes[8..12].copy_from_slice(&res.ecx.to_le_bytes());
        match &bytes {
            b"AuthenticAMD" => CpuVendor::Amd,
            b"GenuineIntel" => CpuVendor::Intel,
            _ => CpuVendor::Other,
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        CpuVendor::Other
    }
}

fn candidate_dll_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        paths.push(dir.join("PawnIOLib.dll"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        paths.push(PathBuf::from(pf).join("PawnIO").join("PawnIOLib.dll"));
    }
    paths.push(PathBuf::from(r"C:\Program Files\PawnIO\PawnIOLib.dll"));
    paths.push(PathBuf::from(r"G:\Program Files\PawnIO\PawnIOLib.dll"));
    paths.push(PathBuf::from("PawnIOLib.dll"));
    paths
}

pub struct PawnIoBackend {
    _lib: Library,
    handle: PawnHandle,
    /// Optional second handle for AMD Family 17h/19h/1Ah RAPL MSR access.
    amd_msr_handle: PawnHandle,
    vendor: CpuVendor,
    intel_tj_max: f32,
    rapl_energy_unit_j: Option<f64>,
    last_energy_raw: Option<(u32, Instant)>,
    last_power_w: Option<f32>,
    execute_fn: FnExecute,
    close_fn: FnClose,
}

// Safety: Owned exclusively by the single background metrics collector thread.
unsafe impl Send for PawnIoBackend {}

impl PawnIoBackend {
    pub fn try_init() -> Result<Self, &'static str> {
        let vendor = detect_cpu_vendor();
        if vendor == CpuVendor::Other {
            return Err("unsupported_cpu");
        }

        let mut loaded_lib = None;
        for p in candidate_dll_paths() {
            if let Ok(lib) = unsafe { Library::new(&p) } {
                loaded_lib = Some(lib);
                break;
            }
        }
        let lib = loaded_lib.ok_or("not_installed")?;

        unsafe {
            let open_fn: FnOpen = *lib.get::<FnOpen>(b"pawnio_open\0").map_err(|_| "bad_dll")?;
            let load_fn: FnLoad = *lib.get::<FnLoad>(b"pawnio_load\0").map_err(|_| "bad_dll")?;
            let execute_fn: FnExecute = *lib
                .get::<FnExecute>(b"pawnio_execute\0")
                .map_err(|_| "bad_dll")?;
            let close_fn: FnClose = *lib
                .get::<FnClose>(b"pawnio_close\0")
                .map_err(|_| "bad_dll")?;

            let mut handle: PawnHandle = std::ptr::null_mut();
            let hr = open_fn(&mut handle);
            if hr < 0 || handle.is_null() {
                return Err("need_admin_or_service");
            }

            let blob = match vendor {
                CpuVendor::Amd => RYZEN_SMU_BLOB,
                CpuVendor::Intel => INTEL_MSR_BLOB,
                CpuVendor::Other => unreachable!(),
            };

            if load_fn(handle, blob.as_ptr(), blob.len()) < 0 {
                let _ = close_fn(handle);
                return Err("load_failed");
            }

            let mut amd_msr_handle: PawnHandle = std::ptr::null_mut();
            if vendor == CpuVendor::Amd {
                let mut h2: PawnHandle = std::ptr::null_mut();
                if open_fn(&mut h2) >= 0 && !h2.is_null() {
                    if load_fn(h2, AMD_FAMILY17_BLOB.as_ptr(), AMD_FAMILY17_BLOB.len()) >= 0 {
                        amd_msr_handle = h2;
                    } else {
                        let _ = close_fn(h2);
                    }
                }
            }

            let mut backend = Self {
                _lib: lib,
                handle,
                amd_msr_handle,
                vendor,
                intel_tj_max: 100.0,
                rapl_energy_unit_j: None,
                last_energy_raw: None,
                last_power_w: None,
                execute_fn,
                close_fn,
            };

            if vendor == CpuVendor::Intel
                && let Some(raw) =
                    backend.exec_one_on(backend.handle, "ioctl_read_msr", INTEL_MSR_TEMP_TARGET)
            {
                let tj = ((raw >> 16) & 0xFF) as f32;
                if (60.0..=125.0).contains(&tj) {
                    backend.intel_tj_max = tj;
                }
            }

            // Initialize RAPL energy unit (Joules per LSB) for CPU Package Power
            let unit_raw = match vendor {
                CpuVendor::Amd if !backend.amd_msr_handle.is_null() => backend.exec_one_on(
                    backend.amd_msr_handle,
                    "ioctl_read_msr",
                    AMD_MSR_RAPL_POWER_UNIT,
                ),
                CpuVendor::Intel => {
                    backend.exec_one_on(backend.handle, "ioctl_read_msr", INTEL_MSR_RAPL_POWER_UNIT)
                }
                _ => None,
            };
            if let Some(raw) = unit_raw {
                let esu = ((raw >> 8) & 0x1F) as i32;
                if (1..=31).contains(&esu) {
                    backend.rapl_energy_unit_j = Some(0.5_f64.powi(esu));
                }
            }

            Ok(backend)
        }
    }

    fn exec_one(&self, fn_name: &str, arg: u64) -> Option<u64> {
        self.exec_one_on(self.handle, fn_name, arg)
    }

    fn exec_one_on(&self, handle: PawnHandle, fn_name: &str, arg: u64) -> Option<u64> {
        if handle.is_null() {
            return None;
        }
        let cname = CString::new(fn_name).ok()?;
        let input = [arg];
        let mut output = [0u64; 1];
        let mut ret_size: usize = 0;
        let hr = unsafe {
            (self.execute_fn)(
                handle,
                cname.as_ptr(),
                input.as_ptr(),
                input.len(),
                output.as_mut_ptr(),
                output.len(),
                &mut ret_size,
            )
        };
        if hr >= 0 && ret_size >= 1 {
            Some(output[0])
        } else {
            None
        }
    }

    pub fn sample_cpu_temp(&self) -> Option<f32> {
        match self.vendor {
            CpuVendor::Amd => {
                let raw = self.exec_one("ioctl_read_smu_register", AMD_THM_TCON_CUR_TMP)? as u32;
                let mut temp_c = ((raw >> 21) & 0x7FF) as f32 * 0.125;
                if (raw & (1 << 19)) != 0 {
                    temp_c -= 49.0;
                }
                if (5.0..=125.0).contains(&temp_c) {
                    Some(temp_c)
                } else {
                    None
                }
            }
            CpuVendor::Intel => {
                let raw = self
                    .exec_one("ioctl_read_msr", INTEL_MSR_PKG_THERM_STATUS)
                    .or_else(|| self.exec_one("ioctl_read_msr", INTEL_MSR_CORE_THERM_STATUS))?;
                let delta = ((raw >> 16) & 0x7F) as f32;
                let temp_c = self.intel_tj_max - delta;
                if (5.0..=125.0).contains(&temp_c) {
                    Some(temp_c)
                } else {
                    None
                }
            }
            CpuVendor::Other => None,
        }
    }
    pub fn sample_cpu_power_w(&mut self) -> Option<f32> {
        let unit_j = self.rapl_energy_unit_j?;
        let raw = match self.vendor {
            CpuVendor::Amd if !self.amd_msr_handle.is_null() => self.exec_one_on(
                self.amd_msr_handle,
                "ioctl_read_msr",
                AMD_MSR_PKG_ENERGY_STAT,
            )?,
            CpuVendor::Intel => {
                self.exec_one_on(self.handle, "ioctl_read_msr", INTEL_MSR_PKG_ENERGY_STAT)?
            }
            _ => return None,
        };
        let cur = (raw & 0xFFFF_FFFF) as u32;
        let now = Instant::now();
        if let Some((prev, prev_t)) = self.last_energy_raw {
            let dt = now.duration_since(prev_t).as_secs_f64();
            if dt >= 0.15 {
                let delta = cur.wrapping_sub(prev) as f64;
                let watts = (delta * unit_j / dt) as f32;
                self.last_energy_raw = Some((cur, now));
                if watts.is_finite() && (0.5..=600.0).contains(&watts) {
                    self.last_power_w = Some(watts);
                }
            }
        } else {
            self.last_energy_raw = Some((cur, now));
        }
        self.last_power_w
    }
}

impl Drop for PawnIoBackend {
    fn drop(&mut self) {
        if !self.amd_msr_handle.is_null() {
            unsafe {
                let _ = (self.close_fn)(self.amd_msr_handle);
            }
        }
        if !self.handle.is_null() {
            unsafe {
                let _ = (self.close_fn)(self.handle);
            }
        }
    }
}

pub struct CpuTempCollector {
    pawnio: Option<PawnIoBackend>,
    last_try: Option<Instant>,
    last_err: &'static str,
}

impl CpuTempCollector {
    pub fn new() -> Self {
        let (pawnio, last_err) = match PawnIoBackend::try_init() {
            Ok(b) => (Some(b), ""),
            Err(e) => (None, e),
        };
        Self {
            pawnio,
            last_try: Some(Instant::now()),
            last_err,
        }
    }

    pub fn sample(&mut self, offset_c: i32) -> (Option<f32>, String) {
        if self.pawnio.is_none() {
            let should_retry = self
                .last_try
                .map(|t| t.elapsed() >= Duration::from_secs(3))
                .unwrap_or(true);
            if should_retry {
                self.last_try = Some(Instant::now());
                match PawnIoBackend::try_init() {
                    Ok(b) => {
                        self.pawnio = Some(b);
                        self.last_err = "";
                    }
                    Err(e) => {
                        self.last_err = e;
                    }
                }
            }
        }

        match self.pawnio.as_ref().and_then(|p| p.sample_cpu_temp()) {
            Some(t) => (
                Some((t + offset_c as f32).clamp(0.0, 125.0)),
                "PawnIO".to_string(),
            ),
            None => (None, self.last_err.to_string()),
        }
    }

    pub fn sample_power_w(&mut self) -> Option<f32> {
        self.pawnio.as_mut().and_then(|p| p.sample_cpu_power_w())
    }
}

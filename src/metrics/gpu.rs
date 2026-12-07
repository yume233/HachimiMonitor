use libloading::{Library, Symbol};
use std::ffi::{CStr, c_char, c_uint, c_void};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::core::PCWSTR;

#[derive(Debug, Clone, Default)]
pub struct GpuSample {
    pub name: String,
    pub usage_pct: Option<f32>,
    pub mem_used_mb: Option<f32>,
    pub mem_total_mb: Option<f32>,
    pub mem_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
    pub fan_pct: Option<u32>,
}

type NvmlReturn = c_uint;
type NvmlDevice = *mut c_void;
const NVML_SUCCESS: NvmlReturn = 0;
const NVML_TEMPERATURE_GPU: c_uint = 0;

#[repr(C)]
#[derive(Default)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

struct NvmlBackend {
    _lib: Library,
    device: NvmlDevice,
    name: String,
    shutdown_fn: unsafe extern "C" fn() -> NvmlReturn,
    get_util: unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> NvmlReturn,
    get_mem: unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> NvmlReturn,
    get_temp: unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn,
    get_power: Option<unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn>,
    get_fan: Option<unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn>,
}

// Safety: NVML handles and function pointers are thread-safe and owned solely by the collector thread.
unsafe impl Send for NvmlBackend {}

impl NvmlBackend {
    fn try_load() -> Option<Self> {
        unsafe {
            let lib = Library::new("nvml.dll")
                .or_else(|_| Library::new(r"C:\Windows\System32\nvml.dll"))
                .ok()?;

            let init_fn: Symbol<unsafe extern "C" fn() -> NvmlReturn> = lib
                .get(b"nvmlInit_v2\0")
                .or_else(|_| lib.get(b"nvmlInit\0"))
                .ok()?;
            if init_fn() != NVML_SUCCESS {
                return None;
            }

            let shutdown_fn: unsafe extern "C" fn() -> NvmlReturn = *lib
                .get::<unsafe extern "C" fn() -> NvmlReturn>(b"nvmlShutdown\0")
                .ok()?;

            let get_count: Symbol<unsafe extern "C" fn(*mut c_uint) -> NvmlReturn> =
                lib.get(b"nvmlDeviceGetCount_v2\0").ok()?;
            let mut count: c_uint = 0;
            if get_count(&mut count) != NVML_SUCCESS || count == 0 {
                shutdown_fn();
                return None;
            }

            let get_handle: Symbol<unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> NvmlReturn> =
                lib.get(b"nvmlDeviceGetHandleByIndex_v2\0").ok()?;
            let mut device: NvmlDevice = std::ptr::null_mut();
            if get_handle(0, &mut device) != NVML_SUCCESS || device.is_null() {
                shutdown_fn();
                return None;
            }

            let mut name_buf = [0i8; 96];
            let name = if let Ok(get_name) =
                lib.get::<unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> NvmlReturn>(
                    b"nvmlDeviceGetName\0",
                ) {
                if get_name(device, name_buf.as_mut_ptr(), name_buf.len() as c_uint) == NVML_SUCCESS
                {
                    CStr::from_ptr(name_buf.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                } else {
                    "NVIDIA GPU".to_string()
                }
            } else {
                "NVIDIA GPU".to_string()
            };

            let get_util = *lib
                .get::<unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> NvmlReturn>(
                    b"nvmlDeviceGetUtilizationRates\0",
                )
                .ok()?;
            let get_mem = *lib
                .get::<unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> NvmlReturn>(
                    b"nvmlDeviceGetMemoryInfo\0",
                )
                .ok()?;
            let get_temp = *lib
                .get::<unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> NvmlReturn>(
                    b"nvmlDeviceGetTemperature\0",
                )
                .ok()?;
            let get_power = lib
                .get::<unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn>(
                    b"nvmlDeviceGetPowerUsage\0",
                )
                .ok()
                .map(|s| *s);
            let get_fan = lib
                .get::<unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> NvmlReturn>(
                    b"nvmlDeviceGetFanSpeed\0",
                )
                .ok()
                .map(|s| *s);

            Some(Self {
                _lib: lib,
                device,
                name,
                shutdown_fn,
                get_util,
                get_mem,
                get_temp,
                get_power,
                get_fan,
            })
        }
    }

    fn sample(&self) -> GpuSample {
        let mut out = GpuSample {
            name: self.name.clone(),
            ..Default::default()
        };
        unsafe {
            let mut util = NvmlUtilization::default();
            if (self.get_util)(self.device, &mut util) == NVML_SUCCESS {
                out.usage_pct = Some((util.gpu as f32).clamp(0.0, 100.0));
            }
            let mut mem = NvmlMemory::default();
            if (self.get_mem)(self.device, &mut mem) == NVML_SUCCESS && mem.total > 0 {
                let used_mb = mem.used as f64 / (1024.0 * 1024.0);
                let total_mb = mem.total as f64 / (1024.0 * 1024.0);
                out.mem_used_mb = Some(used_mb as f32);
                out.mem_total_mb = Some(total_mb as f32);
                out.mem_pct = Some(((used_mb / total_mb) * 100.0).clamp(0.0, 100.0) as f32);
            }
            let mut temp: c_uint = 0;
            if (self.get_temp)(self.device, NVML_TEMPERATURE_GPU, &mut temp) == NVML_SUCCESS {
                out.temp_c = Some(temp as f32);
            }
            if let Some(get_power) = self.get_power {
                let mut mw: c_uint = 0;
                if get_power(self.device, &mut mw) == NVML_SUCCESS {
                    out.power_w = Some(mw as f32 / 1000.0);
                }
            }
            if let Some(get_fan) = self.get_fan {
                let mut fan: c_uint = 0;
                if get_fan(self.device, &mut fan) == NVML_SUCCESS {
                    out.fan_pct = Some(fan);
                }
            }
        }
        out
    }
}

impl Drop for NvmlBackend {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown_fn)();
        }
    }
}

struct PdhGpuFallback {
    query: PDH_HQUERY,
    util_counter: PDH_HCOUNTER,
}

impl PdhGpuFallback {
    fn try_new() -> Option<Self> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != 0 {
                return None;
            }
            let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage\0"
                .encode_utf16()
                .collect();
            let mut counter = PDH_HCOUNTER::default();
            if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                let _ = PdhCloseQuery(query);
                return None;
            }
            let _ = PdhCollectQueryData(query);
            Some(Self {
                query,
                util_counter: counter,
            })
        }
    }

    fn sample(&self) -> GpuSample {
        let mut out = GpuSample {
            name: "GPU (PDH)".to_string(),
            ..Default::default()
        };
        unsafe {
            if PdhCollectQueryData(self.query) == 0 {
                let mut val = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(self.util_counter, PDH_FMT_DOUBLE, None, &mut val)
                    == 0
                {
                    out.usage_pct = Some((val.Anonymous.doubleValue as f32).clamp(0.0, 100.0));
                }
            }
        }
        out
    }
}

impl Drop for PdhGpuFallback {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

pub struct GpuCollector {
    nvml: Option<NvmlBackend>,
    pdh: Option<PdhGpuFallback>,
}

impl GpuCollector {
    pub fn new() -> Self {
        let nvml = NvmlBackend::try_load();
        let pdh = if nvml.is_none() {
            PdhGpuFallback::try_new()
        } else {
            None
        };
        Self { nvml, pdh }
    }

    pub fn sample(&self) -> GpuSample {
        if let Some(ref nvml) = self.nvml {
            nvml.sample()
        } else if let Some(ref pdh) = self.pdh {
            pdh.sample()
        } else {
            GpuSample {
                name: "未检测到支持监控的 GPU".to_string(),
                ..Default::default()
            }
        }
    }
}

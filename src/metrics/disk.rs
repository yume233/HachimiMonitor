use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::core::PCWSTR;

pub struct DiskCollector {
    query: Option<PDH_HQUERY>,
    read_counter: Option<PDH_HCOUNTER>,
    write_counter: Option<PDH_HCOUNTER>,
}

impl DiskCollector {
    pub fn new() -> Self {
        let mut query = None;
        let mut read_counter = None;
        let mut write_counter = None;

        unsafe {
            let mut q = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut q) == 0 {
                let read_path: Vec<u16> = "\\PhysicalDisk(_Total)\\Disk Read Bytes/sec\0"
                    .encode_utf16()
                    .collect();
                let write_path: Vec<u16> = "\\PhysicalDisk(_Total)\\Disk Write Bytes/sec\0"
                    .encode_utf16()
                    .collect();
                let mut rc = PDH_HCOUNTER::default();
                let mut wc = PDH_HCOUNTER::default();
                if PdhAddEnglishCounterW(q, PCWSTR(read_path.as_ptr()), 0, &mut rc) == 0
                    && PdhAddEnglishCounterW(q, PCWSTR(write_path.as_ptr()), 0, &mut wc) == 0
                {
                    let _ = PdhCollectQueryData(q);
                    query = Some(q);
                    read_counter = Some(rc);
                    write_counter = Some(wc);
                } else {
                    let _ = PdhCloseQuery(q);
                }
            }
        }

        Self {
            query,
            read_counter,
            write_counter,
        }
    }

    pub fn sample(&self) -> (f64, f64) {
        let (Some(q), Some(rc), Some(wc)) = (self.query, self.read_counter, self.write_counter)
        else {
            return (0.0, 0.0);
        };
        unsafe {
            if PdhCollectQueryData(q) != 0 {
                return (0.0, 0.0);
            }
            let mut rval = PDH_FMT_COUNTERVALUE::default();
            let mut wval = PDH_FMT_COUNTERVALUE::default();
            let read_bps =
                if PdhGetFormattedCounterValue(rc, PDH_FMT_DOUBLE, None, &mut rval) == 0 {
                    rval.Anonymous.doubleValue.max(0.0)
                } else {
                    0.0
                };
            let write_bps =
                if PdhGetFormattedCounterValue(wc, PDH_FMT_DOUBLE, None, &mut wval) == 0 {
                    wval.Anonymous.doubleValue.max(0.0)
                } else {
                    0.0
                };
            (read_bps, write_bps)
        }
    }
}

impl Drop for DiskCollector {
    fn drop(&mut self) {
        if let Some(q) = self.query {
            unsafe {
                let _ = PdhCloseQuery(q);
            }
        }
    }
}

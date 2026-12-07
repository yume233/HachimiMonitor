use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::PCWSTR;

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Option<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // Retry briefly so an in-place "Restart as Admin" hands off cleanly
        for attempt in 0..12 {
            unsafe {
                let Ok(handle) = CreateMutexW(None, true, PCWSTR(wide.as_ptr())) else {
                    return None;
                };
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    if attempt < 11 {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        continue;
                    }
                    return None;
                }
                return Some(Self { handle });
            }
        }
        None
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

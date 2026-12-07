use crate::plugins::manifest::{LoadedPluginManifest, PluginPermission};
use crate::plugins::protocol::{
    MAX_RESPONSE_LINE_BYTES, PluginActionResponse, PluginPollResponse, PluginRequest,
};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows::Win32::Security::{
    CreateRestrictedToken, DISABLE_MAX_PRIVILEGE, DuplicateTokenEx, SECURITY_ATTRIBUTES,
    SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY,
    TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW,
    CreateProcessWithTokenW, GetCurrentProcess, LOGON_WITH_PROFILE, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread, STARTF_USESTDHANDLES,
    STARTUPINFOW, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};
use windows::core::{PCWSTR, PWSTR};

const POLL_TIMEOUT: Duration = Duration::from_millis(2000);

pub struct SandboxedPluginProcess {
    job: HANDLE,
    process: HANDLE,
    stdin: File,
    line_rx: mpsc::Receiver<Result<String, String>>,
    allow_bar: bool,
    allow_cards: bool,
    allow_notifications: bool,
    allow_clipboard: bool,
}

// Handles are owned exclusively by SandboxedPluginProcess and only accessed under a lock.
unsafe impl Send for SandboxedPluginProcess {}

impl Drop for SandboxedPluginProcess {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateProcess(self.process, 1);
            let _ = CloseHandle(self.process);
            let _ = CloseHandle(self.job);
        }
    }
}

impl SandboxedPluginProcess {
    pub fn spawn(
        loaded: &LoadedPluginManifest,
        granted: &BTreeSet<PluginPermission>,
        data_dir: &Path,
    ) -> Result<Self, String> {
        let allow_spawn = granted.contains(&PluginPermission::ProcessSpawn);
        let allow_bar = granted.contains(&PluginPermission::BarMetrics);
        let allow_cards = granted.contains(&PluginPermission::PopoverCards);
        let allow_notifications = granted.contains(&PluginPermission::Notifications);
        let allow_clipboard = granted.contains(&PluginPermission::ClipboardWrite);
        let mem_limit = loaded.manifest.effective_memory_bytes();

        unsafe {
            // 1. Create Job Object with strict resource limits & kill-on-close.
            let job = CreateJobObjectW(None, PCWSTR::null())
                .map_err(|e| format!("CreateJobObjectW failed: {e}"))?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_PROCESS_MEMORY
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = if allow_spawn { 8 } else { 1 };
            limits.ProcessMemoryLimit = mem_limit;

            if let Err(e) = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) {
                let _ = CloseHandle(job);
                return Err(format!("SetInformationJobObject failed: {e}"));
            }

            // 2. Create inheritable pipes for stdin / stdout.
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: std::ptr::null_mut(),
                bInheritHandle: true.into(),
            };
            let mut stdin_read = HANDLE::default();
            let mut stdin_write = HANDLE::default();
            let mut stdout_read = HANDLE::default();
            let mut stdout_write = HANDLE::default();

            if let Err(e) = CreatePipe(&mut stdin_read, &mut stdin_write, Some(&sa), 0) {
                let _ = CloseHandle(job);
                return Err(format!("CreatePipe(stdin) failed: {e}"));
            }
            if let Err(e) = CreatePipe(&mut stdout_read, &mut stdout_write, Some(&sa), 0) {
                let _ = CloseHandle(stdin_read);
                let _ = CloseHandle(stdin_write);
                let _ = CloseHandle(job);
                return Err(format!("CreatePipe(stdout) failed: {e}"));
            }

            // Ensure host-owned ends are NOT inherited by the child.
            let _ = SetHandleInformation(stdin_write, HANDLE_FLAG_INHERIT.0, Default::default());
            let _ = SetHandleInformation(stdout_read, HANDLE_FLAG_INHERIT.0, Default::default());

            // 3. Acquire a de-elevated / restricted primary token.
            let token = match acquire_restricted_primary_token() {
                Ok(t) => t,
                Err(e) => {
                    let _ = CloseHandle(stdin_read);
                    let _ = CloseHandle(stdin_write);
                    let _ = CloseHandle(stdout_read);
                    let _ = CloseHandle(stdout_write);
                    let _ = CloseHandle(job);
                    return Err(e);
                }
            };

            // 4. Build command line and minimal sanitized environment block.
            let mut cmd_wide = build_command_line(&loaded.resolved_entry, &loaded.manifest.args);
            let cwd_wide = to_wide_null(loaded.dir.as_os_str());
            let env_block = build_sanitized_env(&loaded.manifest.id, data_dir, granted);

            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: stdin_read,
                hStdOutput: stdout_write,
                hStdError: stdout_write,
                ..Default::default()
            };

            let mut pi = PROCESS_INFORMATION::default();
            let flags = CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT;

            // Try CreateProcessAsUserW first (works with restricted tokens & inherits handles cleanly),
            // then fall back to CreateProcessWithTokenW.
            let created = CreateProcessAsUserW(
                Some(token),
                PCWSTR::null(),
                Some(PWSTR(cmd_wide.as_mut_ptr())),
                None,
                None,
                true,
                flags,
                Some(env_block.as_ptr() as *const _),
                PCWSTR(cwd_wide.as_ptr()),
                &si,
                &mut pi,
            );

            let created = match created {
                Ok(()) => Ok(()),
                Err(_) => CreateProcessWithTokenW(
                    token,
                    LOGON_WITH_PROFILE,
                    PCWSTR::null(),
                    Some(PWSTR(cmd_wide.as_mut_ptr())),
                    flags,
                    Some(env_block.as_ptr() as *const _),
                    PCWSTR(cwd_wide.as_ptr()),
                    &si,
                    &mut pi,
                ),
            };

            // Close token & child-side pipe copies in the host regardless of outcome.
            let _ = CloseHandle(token);
            let _ = CloseHandle(stdin_read);
            let _ = CloseHandle(stdout_write);

            if let Err(e) = created {
                let _ = CloseHandle(stdin_write);
                let _ = CloseHandle(stdout_read);
                let _ = CloseHandle(job);
                return Err(format!("Failed to launch sandboxed plugin: {e}"));
            }

            // 5. Assign suspended process to Job Object BEFORE resuming its main thread.
            if let Err(e) = AssignProcessToJobObject(job, pi.hProcess) {
                let _ = TerminateProcess(pi.hProcess, 1);
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
                let _ = CloseHandle(stdin_write);
                let _ = CloseHandle(stdout_read);
                let _ = CloseHandle(job);
                return Err(format!("AssignProcessToJobObject failed: {e}"));
            }

            let _ = ResumeThread(pi.hThread);
            let _ = CloseHandle(pi.hThread);

            let stdin = File::from_raw_handle(stdin_write.0 as RawHandle);
            let stdout = File::from_raw_handle(stdout_read.0 as RawHandle);
            let line_rx = spawn_stdout_reader(stdout);

            Ok(Self {
                job,
                process: pi.hProcess,
                stdin,
                line_rx,
                allow_bar,
                allow_cards,
                allow_notifications,
                allow_clipboard,
            })
        }
    }

    pub fn send_config_changed(&mut self, req: &PluginRequest) -> Result<(), String> {
        let mut line = serde_json::to_string(req).map_err(|e| format!("serialize error: {e}"))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("plugin stdin write failed: {e}"))
    }

    pub fn poll(&mut self, req: &PluginRequest) -> Result<PluginPollResponse, String> {
        let mut line = serde_json::to_string(req).map_err(|e| format!("serialize error: {e}"))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("plugin stdin write failed: {e}"))?;

        let raw_line = match self.line_rx.recv_timeout(POLL_TIMEOUT) {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => return Err(e),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "plugin timed out (>{}ms)",
                    POLL_TIMEOUT.as_millis()
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("plugin process exited unexpectedly".into());
            }
        };

        let parsed: PluginPollResponse = serde_json::from_str(&raw_line)
            .map_err(|e| format!("invalid JSON from plugin: {e}"))?;

        Ok(parsed.sanitize(self.allow_bar, self.allow_cards, self.allow_notifications))
    }

    pub fn invoke_action(&mut self, req: &PluginRequest) -> Result<PluginActionResponse, String> {
        let mut line = serde_json::to_string(req).map_err(|e| format!("serialize error: {e}"))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.flush())
            .map_err(|e| format!("plugin stdin write failed: {e}"))?;

        let raw_line = match self.line_rx.recv_timeout(POLL_TIMEOUT) {
            Ok(Ok(l)) => l,
            Ok(Err(e)) => return Err(e),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "plugin action timed out (>{}ms)",
                    POLL_TIMEOUT.as_millis()
                ));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("plugin process exited unexpectedly".into());
            }
        };

        let parsed: PluginActionResponse = serde_json::from_str(&raw_line)
            .map_err(|e| format!("invalid action JSON from plugin: {e}"))?;

        Ok(parsed.sanitize(self.allow_clipboard, self.allow_notifications))
    }
}

fn spawn_stdout_reader(stdout: File) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("plugin-stdout".into())
        .spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::with_capacity(1024);
            loop {
                buf.clear();
                match read_bounded_line(&mut reader, &mut buf, MAX_RESPONSE_LINE_BYTES) {
                    Ok(0) => break,
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&buf).trim().to_string();
                        if text.is_empty() {
                            continue;
                        }
                        if tx.send(Ok(text)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        break;
                    }
                }
            }
        })
        .ok();
    rx
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> Result<usize, String> {
    let mut total = 0usize;
    loop {
        let available = reader
            .fill_buf()
            .map_err(|e| format!("plugin stdout read error: {e}"))?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_bytes {
                return Err("plugin response exceeded 64KB line limit".into());
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            return Ok(total + take);
        }
        let len = available.len();
        if total + len > max_bytes {
            return Err("plugin response exceeded 64KB line limit".into());
        }
        out.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}

/// Acquires a de-elevated, privilege-stripped primary token so plugins NEVER inherit
/// Administrator privileges from an elevated HachimiMonitor host process.
unsafe fn acquire_restricted_primary_token() -> Result<HANDLE, String> {
    unsafe {
        // Attempt 1: Clone the non-elevated desktop shell (explorer.exe) token.
        let base_token = try_open_shell_token().or_else(|| {
            let mut cur = HANDLE::default();
            if OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY,
                &mut cur,
            )
            .is_ok()
            {
                Some(cur)
            } else {
                None
            }
        });

        let Some(base) = base_token else {
            return Err("failed to open base process token for sandboxing".into());
        };

        // Strip all privileges using CreateRestrictedToken(DISABLE_MAX_PRIVILEGE).
        let mut restricted = HANDLE::default();
        let restrict_res = CreateRestrictedToken(
            base,
            DISABLE_MAX_PRIVILEGE,
            None,
            None,
            None,
            &mut restricted,
        );
        let _ = CloseHandle(base);
        restrict_res.map_err(|e| format!("CreateRestrictedToken failed: {e}"))?;

        let mut primary = HANDLE::default();
        let dup_res = DuplicateTokenEx(
            restricted,
            TOKEN_ASSIGN_PRIMARY
                | TOKEN_DUPLICATE
                | TOKEN_QUERY
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut primary,
        );
        let _ = CloseHandle(restricted);
        dup_res.map_err(|e| format!("DuplicateTokenEx failed: {e}"))?;

        Ok(primary)
    }
}

unsafe fn try_open_shell_token() -> Option<HANDLE> {
    unsafe {
        let shell_hwnd = GetShellWindow();
        if shell_hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(shell_hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut token = HANDLE::default();
        let ok = OpenProcessToken(
            proc,
            TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY,
            &mut token,
        )
        .is_ok();
        let _ = CloseHandle(proc);
        if ok { Some(token) } else { None }
    }
}

fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    for ch in arg.chars() {
        if ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

fn build_command_line(entry: &Path, args: &[String]) -> Vec<u16> {
    let mut cmd = quote_win_arg(&entry.to_string_lossy());
    for a in args {
        cmd.push(' ');
        cmd.push_str(&quote_win_arg(a));
    }
    to_wide_null(cmd.as_ref())
}

fn build_sanitized_env(
    plugin_id: &str,
    data_dir: &Path,
    granted: &BTreeSet<PluginPermission>,
) -> Vec<u16> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for key in ["SystemRoot", "WINDIR", "TEMP", "TMP", "ComSpec"] {
        if let Ok(val) = std::env::var(key) {
            entries.push((key.to_string(), val));
        }
    }
    entries.push(("HACHIMI_PLUGIN_ID".into(), plugin_id.to_string()));
    if granted.contains(&PluginPermission::FilesystemPluginData) {
        entries.push((
            "HACHIMI_PLUGIN_DATA_DIR".into(),
            data_dir.to_string_lossy().to_string(),
        ));
    }
    let perms_csv = granted
        .iter()
        .map(|p| p.as_str())
        .collect::<Vec<_>>()
        .join(",");
    entries.push(("HACHIMI_GRANTED_PERMISSIONS".into(), perms_csv));

    let mut wide: Vec<u16> = Vec::new();
    for (k, v) in entries {
        for u in format!("{k}={v}").encode_utf16() {
            wide.push(u);
        }
        wide.push(0);
    }
    wide.push(0);
    wide
}

fn to_wide_null(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::domain::ipc::auth::{respond_handshake, SessionToken};
use crate::domain::ipc::client::ConcordRpcClient;
use crate::shell::error::{AppError, AppResult};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Computes the lowercase hex SHA-256 digest of a file (streaming 64 KiB chunks).
pub fn file_sha256_hex(path: &Path) -> AppResult<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

/// Verifies that `path` exists and matches `expected_hex` (case-insensitive).
pub fn verify_binary_sha256(path: &Path, expected_hex: &str) -> AppResult<()> {
    let actual = file_sha256_hex(path)?;
    if !actual.eq_ignore_ascii_case(expected_hex.trim()) {
        return Err(AppError::Portable(format!(
            "Concord 内核 SHA-256 校验失败: 期望 {}, 实际 {}",
            expected_hex.trim(),
            actual
        )));
    }
    Ok(())
}

/// Generates a 128-bit random Windows Named Pipe path scoped to Tide07.
pub fn generate_pipe_name() -> String {
    let mut raw = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut raw);
    let mut hex = String::with_capacity(32);
    for byte in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!(r"\\.\pipe\tide07-concord-{hex}")
}

/// Running `concord.exe` Sidecar process bound to a Windows Job Object and
/// paired with an authenticated `ConcordRpcClient`.
pub struct ConcordSidecar {
    pub pid: u32,
    pub client: ConcordRpcClient,
    #[cfg(windows)]
    _process: windows_impl::OwnedProcessAndJob,
}

impl ConcordSidecar {
    /// Launches `concord_bin`, binds it to a `KILL_ON_JOB_CLOSE` Job Object
    /// while suspended with explicit handle-list inheritance, delivers the
    /// session token over `stdin`, authenticates the dialing core over a
    /// DACL-protected Named Pipe, and returns the ready JSON-RPC client.
    pub async fn spawn(concord_bin: &Path, expected_sha256: Option<&str>) -> AppResult<Self> {
        if !concord_bin.is_file() {
            return Err(AppError::NotFound(format!(
                "未找到 Concord 内核文件: {}",
                concord_bin.display()
            )));
        }
        if let Some(expected) = expected_sha256 {
            verify_binary_sha256(concord_bin, expected)?;
        } else if !cfg!(debug_assertions) {
            return Err(AppError::Portable(
                "发布版构建缺少受信任的 Concord 内核 SHA-256 摘要，拒绝启动未知二进制。"
                    .to_string(),
            ));
        }

        #[cfg(windows)]
        {
            windows_impl::spawn_windows(concord_bin).await
        }

        #[cfg(not(windows))]
        {
            let _ = (
                concord_bin,
                CONNECT_TIMEOUT,
                respond_handshake::<tokio::io::DuplexStream>,
                SessionToken::generate,
            );
            Err(AppError::Internal(
                "Concord Sidecar 目前仅在 Windows 平台实现".to_string(),
            ))
        }
    }

    /// Forcefully terminates the sidecar process (also triggered automatically
    /// on Drop via the Job Object).
    pub fn terminate(&self) {
        #[cfg(windows)]
        self._process.terminate();
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::io::Write as _;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};

    use tokio::net::windows::named_pipe::ServerOptions;
    use windows_sys::Win32::Foundation::{
        CloseHandle, LocalFree, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Pipes::{CreatePipe, GetNamedPipeClientProcessId};
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        ResumeThread, TerminateProcess, UpdateProcThreadAttribute, CREATE_NO_WINDOW,
        CREATE_SUSPENDED, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES,
        STARTUPINFOEXW,
    };

    use crate::domain::win_identity::current_user_sid;

    pub struct OwnedProcessAndJob {
        job: HANDLE,
        process: HANDLE,
    }

    // SAFETY: Win32 kernel handles owned exclusively by this struct are closed
    // on Drop and safe to move across threads.
    unsafe impl Send for OwnedProcessAndJob {}
    unsafe impl Sync for OwnedProcessAndJob {}

    impl OwnedProcessAndJob {
        pub fn terminate(&self) {
            if !self.process.is_null() {
                // SAFETY: `self.process` is a valid process handle owned by us.
                unsafe {
                    TerminateProcess(self.process, 1);
                }
            }
        }
    }

    impl Drop for OwnedProcessAndJob {
        fn drop(&mut self) {
            if !self.process.is_null() {
                unsafe {
                    CloseHandle(self.process);
                }
                self.process = std::ptr::null_mut();
            }
            if !self.job.is_null() {
                unsafe {
                    CloseHandle(self.job);
                }
                self.job = std::ptr::null_mut();
            }
        }
    }

    /// RAII wrapper for `PROC_THREAD_ATTRIBUTE_LIST` restricting handle
    /// inheritance strictly to the explicit `[stdin_read, nul_out]` allowlist.
    struct HandleListAttr {
        _backing: Vec<u8>,
        ptr: LPPROC_THREAD_ATTRIBUTE_LIST,
    }

    impl HandleListAttr {
        fn new(handles: &mut [HANDLE]) -> AppResult<Self> {
            let mut size: usize = 0;
            // SAFETY: First call queries required attribute list byte length.
            unsafe {
                InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
            }
            if size == 0 {
                return Err(AppError::Internal("查询进程属性列表大小失败".to_string()));
            }
            let mut backing = vec![0u8; size];
            let ptr = backing.as_mut_ptr().cast::<std::ffi::c_void>();
            // SAFETY: `backing` is sized to `size` bytes.
            let ok = unsafe { InitializeProcThreadAttributeList(ptr, 1, 0, &mut size) };
            if ok == 0 {
                return Err(AppError::Internal("初始化进程属性列表失败".to_string()));
            }
            let attr = Self {
                _backing: backing,
                ptr,
            };
            // SAFETY: `handles` remains alive until `CreateProcessW` returns.
            let ok = unsafe {
                UpdateProcThreadAttribute(
                    attr.ptr,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    handles.as_mut_ptr().cast(),
                    std::mem::size_of_val(handles),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            if ok == 0 {
                return Err(AppError::Internal(
                    "配置子进程句柄继承白名单失败".to_string(),
                ));
            }
            Ok(attr)
        }
    }

    impl Drop for HandleListAttr {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` was initialized by `InitializeProcThreadAttributeList`.
                unsafe {
                    DeleteProcThreadAttributeList(self.ptr);
                }
            }
        }
    }

    fn to_wide_nul(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn create_kill_on_close_job() -> AppResult<HANDLE> {
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(AppError::Internal(
                "创建 Windows Job Object 失败".to_string(),
            ));
        }

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

        let ok = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            unsafe {
                CloseHandle(job);
            }
            return Err(AppError::Internal(
                "配置 Job Object KILL_ON_JOB_CLOSE 失败".to_string(),
            ));
        }
        Ok(job)
    }

    fn create_secured_pipe(
        pipe_name: &str,
        owner_sid: &str,
    ) -> AppResult<tokio::net::windows::named_pipe::NamedPipeServer> {
        let sddl = format!("D:P(A;;GA;;;{owner_sid})");
        let sddl_wide = to_wide_nul(OsStr::new(&sddl));
        let mut sd_ptr: *mut std::ffi::c_void = std::ptr::null_mut();

        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl_wide.as_ptr(),
                SDDL_REVISION_1,
                &mut sd_ptr,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || sd_ptr.is_null() {
            return Err(AppError::Internal(
                "构建 Named Pipe DACL 安全描述符失败".to_string(),
            ));
        }

        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd_ptr,
            bInheritHandle: 0,
        };

        let result = unsafe {
            ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .max_instances(1)
                .create_with_security_attributes_raw(
                    pipe_name,
                    (&mut sa as *mut SECURITY_ATTRIBUTES).cast(),
                )
        };

        unsafe {
            LocalFree(sd_ptr);
        }

        result.map_err(|err| AppError::Internal(format!("创建 Named Pipe 失败: {err}")))
    }

    fn open_nul_write_handle() -> AppResult<HANDLE> {
        let nul_wide = to_wide_nul(OsStr::new("NUL"));
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 1,
        };
        let handle = unsafe {
            CreateFileW(
                nul_wide.as_ptr(),
                FILE_GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &sa,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(AppError::Internal("打开 NUL 输出句柄失败".to_string()));
        }
        Ok(handle)
    }

    fn spawn_suspended_in_job(
        concord_bin: &Path,
        pipe_name: &str,
        token: &SessionToken,
    ) -> AppResult<(u32, OwnedProcessAndJob)> {
        let job = create_kill_on_close_job()?;

        let mut stdin_read: HANDLE = std::ptr::null_mut();
        let mut stdin_write: HANDLE = std::ptr::null_mut();
        let pipe_sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 1,
        };
        let ok = unsafe { CreatePipe(&mut stdin_read, &mut stdin_write, &pipe_sa, 0) };
        if ok == 0 {
            unsafe {
                CloseHandle(job);
            }
            return Err(AppError::Internal("创建 stdin 管道失败".to_string()));
        }

        // Prevent the child from inheriting the write end of its own stdin.
        let set_ok = unsafe { SetHandleInformation(stdin_write, HANDLE_FLAG_INHERIT, 0) };
        if set_ok == 0 {
            unsafe {
                CloseHandle(stdin_read);
                CloseHandle(stdin_write);
                CloseHandle(job);
            }
            return Err(AppError::Internal(
                "清除 stdin 写端句柄继承标志失败".to_string(),
            ));
        }

        let nul_out = match open_nul_write_handle() {
            Ok(h) => h,
            Err(err) => {
                unsafe {
                    CloseHandle(stdin_read);
                    CloseHandle(stdin_write);
                    CloseHandle(job);
                }
                return Err(err);
            }
        };

        let mut inherited_handles = [stdin_read, nul_out];
        let attr = match HandleListAttr::new(&mut inherited_handles) {
            Ok(a) => a,
            Err(err) => {
                unsafe {
                    CloseHandle(stdin_read);
                    CloseHandle(stdin_write);
                    CloseHandle(nul_out);
                    CloseHandle(job);
                }
                return Err(err);
            }
        };

        let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = stdin_read;
        si.StartupInfo.hStdOutput = nul_out;
        si.StartupInfo.hStdError = nul_out;
        si.lpAttributeList = attr.ptr;

        let app_wide = to_wide_nul(concord_bin.as_os_str());
        let cmdline = format!("\"{}\" \"{}\"", concord_bin.display(), pipe_name);
        let mut cmd_wide = to_wide_nul(OsStr::new(&cmdline));
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

        // SAFETY: Uses `EXTENDED_STARTUPINFO_PRESENT` with
        // `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` so *only* `stdin_read` and
        // `nul_out` can be inherited by the child process.
        let ok = unsafe {
            CreateProcessW(
                app_wide.as_ptr(),
                cmd_wide.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                CREATE_NO_WINDOW | CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT,
                std::ptr::null(),
                std::ptr::null(),
                &si.StartupInfo,
                &mut pi,
            )
        };

        drop(attr);
        unsafe {
            CloseHandle(stdin_read);
            CloseHandle(nul_out);
        }

        if ok == 0 {
            unsafe {
                CloseHandle(stdin_write);
                CloseHandle(job);
            }
            return Err(AppError::Internal("启动 concord.exe 进程失败".to_string()));
        }

        let assigned = unsafe { AssignProcessToJobObject(job, pi.hProcess) };
        if assigned == 0 {
            unsafe {
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
                CloseHandle(stdin_write);
                CloseHandle(job);
            }
            return Err(AppError::Internal(
                "将 concord.exe 绑定到 Job Object 失败".to_string(),
            ));
        }

        let resume_res = unsafe { ResumeThread(pi.hThread) };
        unsafe {
            CloseHandle(pi.hThread);
        }
        if resume_res == u32::MAX {
            unsafe {
                TerminateProcess(pi.hProcess, 1);
                CloseHandle(pi.hProcess);
                CloseHandle(stdin_write);
                CloseHandle(job);
            }
            return Err(AppError::Internal(
                "恢复挂起的 concord.exe 主线程失败".to_string(),
            ));
        }

        let token_bytes = format!("{}\n", token.as_str()).into_bytes();
        // SAFETY: `stdin_write` is an owned valid Win32 pipe handle; dropping
        // `stdin_file` closes it and signals EOF to concord's stdin reader.
        let write_res = {
            let mut stdin_file = unsafe { std::fs::File::from_raw_handle(stdin_write) };
            stdin_file.write_all(&token_bytes)
        };

        let owned = OwnedProcessAndJob {
            job,
            process: pi.hProcess,
        };
        if let Err(err) = write_res {
            owned.terminate();
            return Err(AppError::Internal(format!(
                "向 concord.exe stdin 写入会话令牌失败: {err}"
            )));
        }

        Ok((pi.dwProcessId, owned))
    }

    pub async fn spawn_windows(concord_bin: &Path) -> AppResult<ConcordSidecar> {
        let owner_sid = current_user_sid()?;
        let pipe_name = generate_pipe_name();
        let mut server = create_secured_pipe(&pipe_name, &owner_sid)?;
        let token = SessionToken::generate();

        let (pid, owned) = spawn_suspended_in_job(concord_bin, &pipe_name, &token)?;

        let connect_res = tokio::time::timeout(CONNECT_TIMEOUT, server.connect()).await;
        match connect_res {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                owned.terminate();
                return Err(AppError::Internal(format!(
                    "等待 concord.exe 连接 Named Pipe 失败: {err}"
                )));
            }
            Err(_) => {
                owned.terminate();
                return Err(AppError::Internal(
                    "等待 concord.exe 连接 Named Pipe 超时（5s）".to_string(),
                ));
            }
        }

        let mut client_pid: u32 = 0;
        let pid_ok = unsafe {
            GetNamedPipeClientProcessId(server.as_raw_handle() as HANDLE, &mut client_pid)
        };
        if pid_ok == 0 || client_pid != pid {
            owned.terminate();
            return Err(AppError::Conflict(format!(
                "Named Pipe 对端 PID 校验失败（期望 {pid}, 实际 {client_pid}）"
            )));
        }

        if let Err(err) = respond_handshake(&mut server, &token).await {
            owned.terminate();
            return Err(AppError::Internal(format!(
                "Concord IPC 双向认证握手失败: {err}"
            )));
        }

        let client = ConcordRpcClient::spawn(server);
        Ok(ConcordSidecar {
            pid,
            client,
            _process: owned,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_and_verifies_sha256_of_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.bin");
        std::fs::write(&file, b"tide07-concord").unwrap();
        let digest = file_sha256_hex(&file).unwrap();
        assert_eq!(digest.len(), 64);
        verify_binary_sha256(&file, &digest.to_uppercase()).unwrap();
        assert!(verify_binary_sha256(&file, &"0".repeat(64)).is_err());
    }

    #[test]
    fn generates_unique_128bit_named_pipe_paths() {
        let a = generate_pipe_name();
        let b = generate_pipe_name();
        assert!(a.starts_with(r"\\.\pipe\tide07-concord-"));
        assert_ne!(a, b);
    }
}

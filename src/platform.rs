//! Operating-system boundaries for credentials and local IPC.
//! Unsafe is confined to the Win32 and libc calls in this module.

use std::io;
use std::path::Path;

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn restrict_to_user(path: &Path) -> io::Result<()> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn SetNamedSecurityInfoW(
            object_name: *const u16,
            object_type: u32,
            security_info: u32,
            owner: *mut core::ffi::c_void,
            group: *mut core::ffi::c_void,
            dacl: *mut core::ffi::c_void,
            sacl: *mut core::ffi::c_void,
        ) -> u32;
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            string: *const u16,
            revision: u32,
            descriptor: *mut *mut core::ffi::c_void,
            size: *mut u32,
        ) -> i32;
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        fn GetSecurityDescriptorDacl(
            descriptor: *mut core::ffi::c_void,
            present: *mut i32,
            dacl: *mut *mut core::ffi::c_void,
            defaulted: *mut i32,
        ) -> i32;
    }
    const SE_FILE_OBJECT: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
    let wide = wide_null(path.as_os_str());
    let sddl = current_user_sddl("FA")?;
    let mut descriptor = core::ptr::null_mut();
    let status = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            core::ptr::null_mut(),
        )
    };
    if status == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut present = 0;
    let mut defaulted = 0;
    let mut dacl = core::ptr::null_mut();
    let dacl_ok =
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted) };
    if dacl_ok == 0 || present == 0 {
        unsafe { LocalFree(descriptor) };
        return Err(io::Error::other("credential DACL was not produced"));
    }
    let set = unsafe {
        SetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            dacl,
            core::ptr::null_mut(),
        )
    };
    unsafe { LocalFree(descriptor) };
    if set != 0 {
        return Err(io::Error::other(format!(
            "SetNamedSecurityInfoW status {set}"
        )));
    }
    Ok(())
}

#[cfg(unix)]
pub fn restrict_to_user(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    // A directory without the search bit cannot hold the owner's own files.
    let mode = if path.is_dir() { 0o700 } else { 0o600 };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn current_user_sddl(rights: &str) -> io::Result<Vec<u16>> {
    use std::ffi::OsStr;
    use std::ptr;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(
            process: *mut core::ffi::c_void,
            access: u32,
            token: *mut *mut core::ffi::c_void,
        ) -> i32;
        fn GetTokenInformation(
            token: *mut core::ffi::c_void,
            class: u32,
            info: *mut core::ffi::c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut core::ffi::c_void, string: *mut *mut u16) -> i32;
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;
    let mut token = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut needed = 0_u32;
    let _ = unsafe { GetTokenInformation(token, TOKEN_USER, ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        unsafe { CloseHandle(token) };
        return Err(io::Error::last_os_error());
    }
    let words = (needed as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buffer = vec![0_u64; words];
    let informed = unsafe {
        GetTokenInformation(
            token,
            TOKEN_USER,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if informed == 0 {
        unsafe { CloseHandle(token) };
        return Err(io::Error::last_os_error());
    }
    const _: () = assert!(cfg!(target_pointer_width = "64"));
    let sid = buffer[0] as *mut core::ffi::c_void;
    let mut sid_string = ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut sid_string) };
    unsafe { CloseHandle(token) };
    if converted == 0 || sid_string.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut chars = Vec::new();
    unsafe {
        let mut cursor = sid_string;
        while *cursor != 0 {
            chars.push(*cursor);
            cursor = cursor.add(1);
        }
        LocalFree(sid_string.cast());
    }
    let sid_text =
        String::from_utf16(&chars).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(wide_null(OsStr::new(&format!(
        "D:P(A;;{rights};;;{sid_text})"
    ))))
}

#[cfg(windows)]
fn wide_null(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod pipe {
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
    use std::ptr;
    use std::time::{Duration, Instant};

    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const PIPE_WAIT: u32 = 0;
    const PIPE_NOWAIT: u32 = 1;
    const ERROR_NO_DATA: i32 = 232;
    const ERROR_PIPE_CONNECTED: i32 = 535;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max_instances: u32,
            out_buffer: u32,
            in_buffer: u32,
            default_timeout: u32,
            security: *mut SecurityAttributes,
        ) -> RawHandle;
        fn ConnectNamedPipe(pipe: RawHandle, overlapped: *mut core::ffi::c_void) -> i32;
        fn ReadFile(
            file: RawHandle,
            buffer: *mut core::ffi::c_void,
            length: u32,
            read: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn SetNamedPipeHandleState(
            pipe: RawHandle,
            mode: *const u32,
            max_collection_count: *const u32,
            collect_data_timeout: *const u32,
        ) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut core::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: RawHandle,
        ) -> RawHandle;
        fn GetLastError() -> u32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            string: *const u16,
            revision: u32,
            descriptor: *mut *mut core::ffi::c_void,
            size: *mut u32,
        ) -> i32;
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut core::ffi::c_void,
        inherit: i32,
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub struct ServerPipe {
        file: File,
    }

    impl ServerPipe {
        pub fn accept(endpoint: &str) -> io::Result<Self> {
            if !endpoint.starts_with(r"\\.\pipe\") || endpoint.contains("..") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "endpoint is not a local pipe",
                ));
            }
            let name = wide(OsStr::new(endpoint));
            let sddl = super::current_user_sddl("GA")?;
            let mut descriptor = ptr::null_mut();
            let converted = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    1,
                    &mut descriptor,
                    ptr::null_mut(),
                )
            };
            if converted == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut security = SecurityAttributes {
                length: std::mem::size_of::<SecurityAttributes>() as u32,
                descriptor,
                inherit: 0,
            };
            let handle = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    &mut security,
                )
            };
            unsafe { LocalFree(descriptor) };
            if handle == usize::MAX as RawHandle || handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let file = unsafe { File::from_raw_handle(handle) };
            let connected = unsafe { ConnectNamedPipe(handle, ptr::null_mut()) };
            if connected == 0 {
                let error = unsafe { GetLastError() };
                if error as i32 != ERROR_PIPE_CONNECTED {
                    return Err(io::Error::from_raw_os_error(error as i32));
                }
            }
            Ok(Self { file })
        }

        pub(crate) fn read_frame(&mut self, timeout: Duration) -> io::Result<Vec<u8>> {
            self.set_wait_mode(PIPE_NOWAIT)?;
            let result = super::read_frame(FrameReader {
                file: &mut self.file,
                deadline: Instant::now() + timeout,
            });
            // The caller sends a final error and closes on timeout. Keep that write nonblocking.
            if !matches!(&result, Err(error) if error.kind() == io::ErrorKind::TimedOut) {
                let restored = self.set_wait_mode(PIPE_WAIT);
                return result.and_then(|body| restored.map(|()| body));
            }
            result
        }

        fn set_wait_mode(&self, mode: u32) -> io::Result<()> {
            let changed = unsafe {
                SetNamedPipeHandleState(self.file.as_raw_handle(), &mode, ptr::null(), ptr::null())
            };
            if changed == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    struct FrameReader<'a> {
        file: &'a mut File,
        deadline: Instant,
    }

    impl Read for FrameReader<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let length = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
            loop {
                let remaining = self.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                let mut read = 0;
                // File::read can translate a Windows pipe error to EOF before we see it.
                let completed = unsafe {
                    ReadFile(
                        self.file.as_raw_handle(),
                        buffer.as_mut_ptr().cast(),
                        length,
                        &mut read,
                        ptr::null_mut(),
                    )
                };
                if completed != 0 {
                    return Ok(read as usize);
                }
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_NO_DATA) {
                    return Err(error);
                }
                std::thread::sleep(remaining.min(Duration::from_millis(10)));
            }
        }
    }

    impl Write for ServerPipe {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.file.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    pub struct Listener {
        endpoint: String,
    }

    impl Listener {
        pub fn bind(endpoint: &str) -> io::Result<Self> {
            if !endpoint_is_local(endpoint) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "endpoint is not a local pipe",
                ));
            }
            Ok(Self {
                endpoint: endpoint.to_string(),
            })
        }

        pub fn accept(&self) -> io::Result<ServerPipe> {
            ServerPipe::accept(&self.endpoint)
        }
    }

    pub struct Client {
        file: File,
    }

    impl Read for Client {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.file.read(buffer)
        }
    }

    impl Write for Client {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.file.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    /// Connect to the broker. Between two accepts every pipe instance is
    /// taken for a moment; a client that arrives then waits for the next
    /// one instead of failing.
    pub fn connect(endpoint: &str) -> io::Result<Client> {
        const ERROR_PIPE_BUSY: i32 = 231;
        let name = wide(OsStr::new(endpoint));
        let give_up = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut pause = std::time::Duration::from_millis(1);
        loop {
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    0x8000_0000 | 0x4000_0000,
                    0,
                    ptr::null_mut(),
                    3,
                    0x80,
                    ptr::null_mut(),
                )
            };
            if handle != usize::MAX as RawHandle && !handle.is_null() {
                return Ok(Client {
                    file: unsafe { File::from_raw_handle(handle) },
                });
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_PIPE_BUSY) || std::time::Instant::now() >= give_up
            {
                return Err(error);
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(std::time::Duration::from_millis(20));
        }
    }

    pub fn endpoint_is_local(endpoint: &str) -> bool {
        endpoint.starts_with(r"\\.\pipe\") && !endpoint.contains("..")
    }
}

#[cfg(unix)]
pub mod pipe {
    use std::fs;
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;

    pub struct ServerPipe {
        stream: UnixStream,
    }

    impl ServerPipe {
        pub fn accept(endpoint: &str) -> io::Result<Self> {
            let path = Path::new(endpoint);
            if !path.is_absolute() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "socket path must be absolute",
                ));
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
                let mut permissions = fs::metadata(parent)?.permissions();
                use std::os::unix::fs::PermissionsExt;
                permissions.set_mode(0o700);
                fs::set_permissions(parent, permissions)?;
            }
            let _ = fs::remove_file(path);
            let listener = UnixListener::bind(path)?;
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(path)?.permissions();
            permissions.set_mode(0o600);
            fs::set_permissions(path, permissions)?;
            let (stream, _) = listener.accept()?;
            Ok(Self { stream })
        }

        pub(crate) fn read_frame(&mut self, _timeout: std::time::Duration) -> io::Result<Vec<u8>> {
            super::read_frame(self)
        }
    }

    impl io::Read for ServerPipe {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            use std::io::Read;
            self.stream.read(buffer)
        }
    }

    impl io::Write for ServerPipe {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            use std::io::Write;
            self.stream.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
            use std::io::Write;
            self.stream.flush()
        }
    }

    pub struct Listener {
        listener: UnixListener,
    }

    impl Listener {
        pub fn bind(endpoint: &str) -> io::Result<Self> {
            let path = Path::new(endpoint);
            if !path.is_absolute() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "socket path must be absolute",
                ));
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = fs::metadata(parent)?.permissions();
                permissions.set_mode(0o700);
                fs::set_permissions(parent, permissions)?;
            }
            let _ = fs::remove_file(path);
            let listener = UnixListener::bind(path)?;
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(path)?.permissions();
            permissions.set_mode(0o600);
            fs::set_permissions(path, permissions)?;
            Ok(Self { listener })
        }

        pub fn accept(&self) -> io::Result<ServerPipe> {
            let (stream, _) = self.listener.accept()?;
            Ok(ServerPipe { stream })
        }
    }

    pub struct Client {
        stream: UnixStream,
    }

    impl io::Read for Client {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            use std::io::Read;
            self.stream.read(buffer)
        }
    }

    impl io::Write for Client {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            use std::io::Write;
            self.stream.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
            use std::io::Write;
            self.stream.flush()
        }
    }

    pub fn connect(endpoint: &str) -> io::Result<Client> {
        Ok(Client {
            stream: UnixStream::connect(endpoint)?,
        })
    }

    pub fn endpoint_is_local(endpoint: &str) -> bool {
        Path::new(endpoint).is_absolute()
    }
}

pub fn endpoint_is_local(endpoint: &str) -> bool {
    pipe::endpoint_is_local(endpoint)
}

pub fn reject_reparse(path: &Path) -> io::Result<()> {
    use std::path::{Component, PathBuf};
    let mut current = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => current.push(component),
            Component::CurDir | Component::ParentDir => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "path contains a relative component",
                ));
            }
            Component::Normal(_) => current.push(component),
        }
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "path traverses a symlink",
                    ));
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "path traverses a reparse point",
                        ));
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub fn create_exclusive(path: &Path) -> io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// Result of inspecting a lock pid. Access denial is inaccessible, not death.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessQuery {
    NotRunning,
    Inaccessible {
        os_error: i32,
    },
    Running {
        image: String,
        owner_sid: String,
        created_ms: u128,
    },
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn token_user_sid(process: *mut core::ffi::c_void) -> io::Result<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(
            process: *mut core::ffi::c_void,
            access: u32,
            token: *mut *mut core::ffi::c_void,
        ) -> i32;
        fn GetTokenInformation(
            token: *mut core::ffi::c_void,
            class: u32,
            info: *mut core::ffi::c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut core::ffi::c_void, string: *mut *mut u16) -> i32;
        fn LocalFree(memory: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;
    let mut token = core::ptr::null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut needed = 0_u32;
    let _ =
        unsafe { GetTokenInformation(token, TOKEN_USER, core::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        unsafe { CloseHandle(token) };
        return Err(io::Error::last_os_error());
    }
    let words = (needed as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buffer = vec![0_u64; words];
    let informed = unsafe {
        GetTokenInformation(
            token,
            TOKEN_USER,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if informed == 0 {
        unsafe { CloseHandle(token) };
        return Err(io::Error::last_os_error());
    }
    const _: () = assert!(cfg!(target_pointer_width = "64"));
    let sid = buffer[0] as *mut core::ffi::c_void;
    let mut sid_string = core::ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut sid_string) };
    unsafe { CloseHandle(token) };
    if converted == 0 || sid_string.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut chars = Vec::new();
    unsafe {
        let mut cursor = sid_string;
        while *cursor != 0 {
            chars.push(*cursor);
            cursor = cursor.add(1);
        }
        LocalFree(sid_string.cast());
    }
    String::from_utf16(&chars).map_err(|error| io::Error::other(error.to_string()))
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn current_user_sid() -> io::Result<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
    }
    unsafe { token_user_sid(GetCurrentProcess()) }
}

#[cfg(unix)]
pub fn current_user_sid() -> io::Result<String> {
    Ok(unsafe { libc_uid() }.to_string())
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn libc_uid() -> u32 {
    unsafe extern "C" {
        fn getuid() -> u32;
    }
    unsafe { getuid() }
}

/// Inspect a pid without treating access denial as death.
/// The full image path and owner SID are returned for a running process.
/// A basename is not an identity.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn inspect_process(pid: u32) -> ProcessQuery {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
        fn GetExitCodeProcess(handle: *mut core::ffi::c_void, exit_code: *mut u32) -> i32;
        fn QueryFullProcessImageNameW(
            handle: *mut core::ffi::c_void,
            flags: u32,
            name: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn GetProcessTimes(
            handle: *mut core::ffi::c_void,
            created: *mut FileTime,
            exited: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
    }
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    const STILL_ACTIVE: u32 = 259;
    const ERROR_INVALID_PARAMETER: i32 = 87;
    if pid == 0 {
        return ProcessQuery::NotRunning;
    }
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_QUERY_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        let os_error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if os_error == ERROR_INVALID_PARAMETER {
            return ProcessQuery::NotRunning;
        }
        return ProcessQuery::Inaccessible { os_error };
    }
    let mut code = 0_u32;
    if unsafe { GetExitCodeProcess(handle, &mut code) } == 0 {
        let os_error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { os_error };
    }
    if code != STILL_ACTIVE {
        unsafe { CloseHandle(handle) };
        return ProcessQuery::NotRunning;
    }
    let mut created = FileTime { low: 0, high: 0 };
    let mut exited = FileTime { low: 0, high: 0 };
    let mut kernel = FileTime { low: 0, high: 0 };
    let mut user = FileTime { low: 0, high: 0 };
    if unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        let os_error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { os_error };
    }
    let created_ms = filetime_unix_ms(created.low, created.high);
    let mut buffer = vec![0_u16; 32_768];
    let mut size = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) } == 0
        || size as usize > buffer.len()
    {
        let os_error = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { os_error };
    }
    let image = String::from_utf16_lossy(&buffer[..size as usize]);
    let owner = token_user_sid(handle);
    unsafe { CloseHandle(handle) };
    match owner {
        Ok(owner_sid) => ProcessQuery::Running {
            image,
            owner_sid,
            created_ms,
        },
        Err(error) => ProcessQuery::Inaccessible {
            os_error: error.raw_os_error().unwrap_or(0),
        },
    }
}

#[cfg(windows)]
fn filetime_unix_ms(low: u32, high: u32) -> u128 {
    let ticks = (u64::from(high) << 32) | u64::from(low);
    // 100 ns ticks from 1601-01-01 to 1970-01-01. One zero short makes every
    // live process look newer than its lock and clears an unproven pid.
    const FILETIME_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
    let unix_100ns = ticks.saturating_sub(FILETIME_UNIX_EPOCH_100NS);
    u128::from(unix_100ns / 10_000)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn filetime_unix_epoch_is_zero_milliseconds() {
        assert_eq!(super::filetime_unix_ms(0xD53E_8000, 0x019D_B1DE), 0);
        assert_eq!(
            super::filetime_unix_ms(0xD53E_8000 + 10_000_000, 0x019D_B1DE),
            1_000
        );
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub fn inspect_process(pid: u32) -> ProcessQuery {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    if pid == 0 {
        return ProcessQuery::NotRunning;
    }
    if unsafe { kill(pid as i32, 0) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::PermissionDenied {
            return ProcessQuery::Inaccessible {
                os_error: error.raw_os_error().unwrap_or(1),
            };
        }
        return ProcessQuery::NotRunning;
    }
    match std::fs::read_link(format!("/proc/{pid}/exe")) {
        Ok(path) => ProcessQuery::Running {
            image: path.to_string_lossy().into_owned(),
            owner_sid: libc_uid().to_string(),
            created_ms: 0,
        },
        Err(error) => ProcessQuery::Inaccessible {
            os_error: error.raw_os_error().unwrap_or(0),
        },
    }
}

pub fn read_frame(mut reader: impl std::io::Read) -> io::Result<Vec<u8>> {
    let mut length_bytes = [0_u8; 4];
    reader.read_exact(&mut length_bytes)?;
    let length = u32::from_be_bytes(length_bytes) as usize;
    if length > 8 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame exceeds 8 MiB",
        ));
    }
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body)?;
    Ok(body)
}

pub fn write_frame(mut writer: impl std::io::Write, body: &[u8]) -> io::Result<()> {
    if body.len() > 8 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame exceeds 8 MiB",
        ));
    }
    writer.write_all(&(body.len() as u32).to_be_bytes())?;
    writer.write_all(body)?;
    writer.flush()
}

/// Seconds the local clock is ahead of UTC now. Zero where the system does
/// not say, so a time then reads as UTC.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn utc_offset_seconds() -> i64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FileTimeToSystemTime(file: *const u64, system: *mut [u16; 8]) -> i32;
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const core::ffi::c_void,
            utc: *const [u16; 8],
            local: *mut [u16; 8],
        ) -> i32;
        fn SystemTimeToFileTime(system: *const [u16; 8], file: *mut u64) -> i32;
        fn GetSystemTimeAsFileTime(file: *mut u64);
    }
    const TICKS: i64 = 10_000_000;
    let (mut now, mut there) = (0_u64, 0_u64);
    let (mut utc, mut local) = ([0_u16; 8], [0_u16; 8]);
    // SAFETY: each pointer is to a local of the size the call documents:
    // FILETIME is two 32-bit halves of a 64-bit count and SYSTEMTIME eight
    // 16-bit fields; a null zone means the active one.
    let known = unsafe {
        GetSystemTimeAsFileTime(&mut now);
        now -= now % TICKS.unsigned_abs();
        FileTimeToSystemTime(&now, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
            && SystemTimeToFileTime(&local, &mut there) != 0
    };
    if known {
        (there.cast_signed() - now.cast_signed()) / TICKS
    } else {
        0
    }
}

#[cfg(not(windows))]
pub fn utc_offset_seconds() -> i64 {
    0
}

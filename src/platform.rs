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
    if dacl_ok == 0 {
        let error = io::Error::last_os_error();
        unsafe { LocalFree(descriptor) };
        return Err(error);
    }
    if present == 0 || dacl.is_null() {
        unsafe { LocalFree(descriptor) };
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "credential DACL was not produced",
        ));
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
        return Err(io::Error::from_raw_os_error(set as i32));
    }
    Ok(())
}

#[cfg(unix)]
pub fn restrict_to_user(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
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
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(token) };
        return Err(error);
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
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(token) };
        return Err(error);
    }
    const _: () = assert!(cfg!(target_pointer_width = "64"));
    let sid = buffer[0] as *mut core::ffi::c_void;
    let mut sid_string = ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut sid_string) };
    let error = (converted == 0).then(io::Error::last_os_error);
    unsafe { CloseHandle(token) };
    if let Some(error) = error {
        return Err(error);
    }
    if sid_string.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SID string was absent",
        ));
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
    let sid_text = decode_sid(&chars)?;
    Ok(wide_null(OsStr::new(&format!(
        "D:P(A;;{rights};;;{sid_text})"
    ))))
}

#[cfg(windows)]
fn decode_sid(chars: &[u16]) -> io::Result<String> {
    String::from_utf16(chars)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "SID is not valid UTF-16"))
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
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::ptr;
    use std::time::{Duration, Instant};

    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const ERROR_IO_PENDING: i32 = 997;
    const ERROR_PIPE_CONNECTED: i32 = 535;
    const WAIT_TIMEOUT: i32 = 258;
    const INFINITE: u32 = u32::MAX;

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
        fn ConnectNamedPipe(pipe: RawHandle, overlapped: *mut Overlapped) -> i32;
        fn CreateEventW(
            attributes: *const SecurityAttributes,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> RawHandle;
        fn ReadFile(
            file: RawHandle,
            buffer: *mut core::ffi::c_void,
            length: u32,
            read: *mut u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn WriteFile(
            file: RawHandle,
            buffer: *const core::ffi::c_void,
            length: u32,
            written: *mut u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn GetOverlappedResultEx(
            file: RawHandle,
            overlapped: *mut Overlapped,
            transferred: *mut u32,
            milliseconds: u32,
            alertable: i32,
        ) -> i32;
        fn GetOverlappedResult(
            file: RawHandle,
            overlapped: *mut Overlapped,
            transferred: *mut u32,
            wait: i32,
        ) -> i32;
        fn CancelIoEx(file: RawHandle, overlapped: *mut Overlapped) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut core::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: RawHandle,
        ) -> RawHandle;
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

    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: [u32; 2],
        event: RawHandle,
    }

    fn overlapped(event: &OwnedHandle) -> Overlapped {
        Overlapped {
            internal: 0,
            internal_high: 0,
            offset: [0; 2],
            event: event.as_raw_handle(),
        }
    }

    fn finish_io_or_cancel_and_wait_for_buffer_release(
        file: RawHandle,
        operation: *mut Overlapped,
        milliseconds: u32,
    ) -> io::Result<usize> {
        let mut count = 0;
        let completed =
            unsafe { GetOverlappedResultEx(file, operation, &mut count, milliseconds, 0) };
        if completed != 0 {
            return Ok(count as usize);
        }
        let error = io::Error::last_os_error();
        // SAFETY: cancellation can race completion. Wait until the kernel releases the operation and its buffer before either leaves scope.
        unsafe {
            CancelIoEx(file, operation);
            GetOverlappedResult(file, operation, &mut count, 1);
        }
        if error.raw_os_error() == Some(WAIT_TIMEOUT) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Err(error)
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub struct ServerPipe {
        file: File,
        event: OwnedHandle,
        accepted_at: Instant,
        read_timed_out: bool,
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
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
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
            let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            let event = unsafe { OwnedHandle::from_raw_handle(event) };
            let mut operation = overlapped(&event);
            let operation = &raw mut operation;
            let connected = unsafe { ConnectNamedPipe(handle, operation) };
            if connected == 0 {
                let error = io::Error::last_os_error();
                match error.raw_os_error() {
                    Some(ERROR_PIPE_CONNECTED) => {}
                    Some(ERROR_IO_PENDING) => {
                        finish_io_or_cancel_and_wait_for_buffer_release(
                            handle, operation, INFINITE,
                        )?;
                    }
                    _ => return Err(error),
                }
            }
            Ok(Self {
                file,
                event,
                accepted_at: Instant::now(),
                read_timed_out: false,
            })
        }

        pub(crate) fn read_frame(
            &mut self,
            timeout: Duration,
            authenticated: bool,
        ) -> io::Result<Vec<u8>> {
            let deadline = (!authenticated).then(|| self.accepted_at + timeout);
            let result = super::read_frame_with_deadline(timeout, deadline, |buffer, deadline| {
                self.read(buffer, deadline)
            });
            if matches!(&result, Err(error) if error.kind() == io::ErrorKind::TimedOut) {
                self.read_timed_out = true;
            }
            result
        }

        fn read(&self, buffer: &mut [u8], remaining: Option<Duration>) -> io::Result<usize> {
            let wait_ms = remaining.map_or(INFINITE, wait_millis);
            let handle = self.file.as_raw_handle();
            let mut operation = overlapped(&self.event);
            let operation = &raw mut operation;
            let started = unsafe {
                ReadFile(
                    handle,
                    buffer.as_mut_ptr().cast(),
                    buffer.len().min(u32::MAX as usize) as u32,
                    ptr::null_mut(),
                    operation,
                )
            };
            complete_transfer(handle, operation, started, wait_ms)
        }
    }

    fn complete_transfer(
        file: RawHandle,
        operation: *mut Overlapped,
        started: i32,
        wait_ms: u32,
    ) -> io::Result<usize> {
        if started == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_IO_PENDING) {
                return Err(error);
            }
        }
        finish_io_or_cancel_and_wait_for_buffer_release(file, operation, wait_ms)
    }

    fn wait_millis(duration: Duration) -> u32 {
        let millis = duration.as_nanos().div_ceil(1_000_000);
        millis.min(u128::from(INFINITE - 1)) as u32
    }

    impl ServerPipe {
        pub(crate) fn write_frame(&self, body: &[u8], timeout: Duration) -> io::Result<()> {
            let timeout = if self.read_timed_out {
                Duration::ZERO
            } else {
                timeout
            };
            super::write_frame_with_deadline(body, timeout, |buffer, remaining| {
                self.write(buffer, wait_millis(remaining))
            })
        }

        fn write(&self, buffer: &[u8], wait_ms: u32) -> io::Result<usize> {
            let handle = self.file.as_raw_handle();
            let mut operation = overlapped(&self.event);
            let operation = &raw mut operation;
            let started = unsafe {
                WriteFile(
                    handle,
                    buffer.as_ptr().cast(),
                    buffer.len().min(u32::MAX as usize) as u32,
                    ptr::null_mut(),
                    operation,
                )
            };
            complete_transfer(handle, operation, started, wait_ms)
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
    use std::io::{self, Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::{Duration, Instant};

    pub struct ServerPipe {
        stream: UnixStream,
        accepted_at: Instant,
        read_timed_out: bool,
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
            Ok(Self::new(stream))
        }

        fn new(stream: UnixStream) -> Self {
            Self {
                stream,
                accepted_at: Instant::now(),
                read_timed_out: false,
            }
        }

        pub(crate) fn read_frame(
            &mut self,
            timeout: Duration,
            authenticated: bool,
        ) -> io::Result<Vec<u8>> {
            let deadline = (!authenticated).then(|| self.accepted_at + timeout);
            let result = super::read_frame_with_deadline(timeout, deadline, |buffer, remaining| {
                self.stream.set_read_timeout(remaining)?;
                self.stream.read(buffer).map_err(|error| {
                    if error.kind() == io::ErrorKind::WouldBlock {
                        return io::ErrorKind::TimedOut.into();
                    }
                    error
                })
            });
            if matches!(&result, Err(error) if error.kind() == io::ErrorKind::TimedOut) {
                self.read_timed_out = true;
                self.stream.set_nonblocking(true)?;
            }
            result
        }
    }

    impl ServerPipe {
        pub(crate) fn write_frame(&self, body: &[u8], timeout: Duration) -> io::Result<()> {
            let timeout = if self.read_timed_out {
                Duration::ZERO
            } else {
                timeout
            };
            super::write_frame_with_deadline(body, timeout, |buffer, remaining| {
                if !self.read_timed_out {
                    self.stream.set_write_timeout(Some(remaining))?;
                }
                (&self.stream).write(buffer).map_err(|error| {
                    if error.kind() == io::ErrorKind::WouldBlock {
                        return io::ErrorKind::TimedOut.into();
                    }
                    error
                })
            })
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
            let listener = Self {
                listener: UnixListener::bind(path)?,
            };
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(path)?.permissions();
            permissions.set_mode(0o600);
            fs::set_permissions(path, permissions)?;
            Ok(listener)
        }

        pub fn accept(&self) -> io::Result<ServerPipe> {
            let (stream, _) = self.listener.accept()?;
            Ok(ServerPipe::new(stream))
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            if let Ok(address) = self.listener.local_addr()
                && let Some(path) = address.as_pathname()
            {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub struct Client {
        stream: UnixStream,
    }

    impl io::Read for Client {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.stream.read(buffer)
        }
    }

    impl io::Write for Client {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.stream.write(buffer)
        }
        fn flush(&mut self) -> io::Result<()> {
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
#[derive(Debug)]
pub enum ProcessQuery {
    NotRunning,
    Inaccessible {
        error: io::Error,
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
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(token) };
        return Err(error);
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
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(token) };
        return Err(error);
    }
    const _: () = assert!(cfg!(target_pointer_width = "64"));
    let sid = buffer[0] as *mut core::ffi::c_void;
    let mut sid_string = core::ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut sid_string) };
    let error = (converted == 0).then(io::Error::last_os_error);
    unsafe { CloseHandle(token) };
    if let Some(error) = error {
        return Err(error);
    }
    if sid_string.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "SID string was absent",
        ));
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
    decode_sid(&chars)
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
    Ok(libc_uid().to_string())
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
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER) {
            return ProcessQuery::NotRunning;
        }
        return ProcessQuery::Inaccessible { error };
    }
    let mut code = 0_u32;
    if unsafe { GetExitCodeProcess(handle, &mut code) } == 0 {
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { error };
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
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { error };
    }
    let created_ms = filetime_unix_ms(created.low, created.high);
    let mut buffer = vec![0_u16; 32_768];
    let mut size = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size) } == 0 {
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible { error };
    }
    if size as usize > buffer.len() {
        unsafe { CloseHandle(handle) };
        return ProcessQuery::Inaccessible {
            error: io::ErrorKind::InvalidData.into(),
        };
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
        Err(error) => ProcessQuery::Inaccessible { error },
    }
}

#[cfg(windows)]
fn filetime_unix_ms(low: u32, high: u32) -> u128 {
    let ticks = (u64::from(high) << 32) | u64::from(low);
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
            return ProcessQuery::Inaccessible { error };
        }
        return ProcessQuery::NotRunning;
    }
    match std::fs::read_link(format!("/proc/{pid}/exe")) {
        Ok(path) => ProcessQuery::Running {
            image: path.to_string_lossy().into_owned(),
            owner_sid: libc_uid().to_string(),
            created_ms: 0,
        },
        Err(error) => ProcessQuery::Inaccessible { error },
    }
}

fn read_frame_with_deadline(
    timeout: std::time::Duration,
    deadline: Option<std::time::Instant>,
    receive: impl FnMut(&mut [u8], Option<std::time::Duration>) -> io::Result<usize>,
) -> io::Result<Vec<u8>> {
    use std::time::{Duration, Instant};

    struct Reader<F> {
        timeout: Duration,
        deadline: Option<Instant>,
        receive: F,
    }

    impl<F: FnMut(&mut [u8], Option<Duration>) -> io::Result<usize>> std::io::Read for Reader<F> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if buffer.is_empty() {
                return Ok(0);
            }
            if let Some(deadline) = self.deadline {
                return (self.receive)(buffer, Some(remaining_time(deadline)?));
            }
            let read = (self.receive)(&mut buffer[..1], None)?;
            if read != 0 {
                self.deadline = Some(Instant::now() + self.timeout);
            }
            Ok(read)
        }
    }

    read_frame(Reader {
        timeout,
        deadline,
        receive,
    })
}

fn remaining_time(deadline: std::time::Instant) -> io::Result<std::time::Duration> {
    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
    if remaining.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    Ok(remaining)
}

fn write_frame_with_deadline(
    body: &[u8],
    timeout: std::time::Duration,
    mut send: impl FnMut(&[u8], std::time::Duration) -> io::Result<usize>,
) -> io::Result<()> {
    struct Writer<F>(F);

    impl<F: FnMut(&[u8]) -> io::Result<usize>> std::io::Write for Writer<F> {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            (self.0)(buffer)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let deadline = std::time::Instant::now() + timeout;
    write_frame(
        Writer(|buffer: &[u8]| {
            let remaining = if timeout.is_zero() {
                timeout
            } else {
                remaining_time(deadline)?
            };
            send(buffer, remaining)
        }),
        body,
    )
}

#[test]
fn frame_write_propagates_timeout_after_header() {
    use std::time::Duration;

    let body = b"response";
    let timeout = Duration::from_secs(10);
    let mut transfers = 0;
    let error = write_frame_with_deadline(body, timeout, |buffer, remaining| {
        assert!(remaining > Duration::ZERO && remaining <= timeout);
        transfers += 1;
        if transfers == 1 {
            assert_eq!(buffer, (body.len() as u32).to_be_bytes());
            return Ok(buffer.len());
        }
        assert_eq!(buffer, body);
        Err(io::ErrorKind::TimedOut.into())
    })
    .expect_err("a partial frame must fail");
    assert_eq!(transfers, 2);
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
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
    // SAFETY: FILETIME has two 32-bit fields and SYSTEMTIME has eight 16-bit fields. The pointers refer to those layouts, and a null zone selects the current time zone.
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

//! The private channel between Anubis and its helper.
//!
//! Anubis listens and the helper connects: the helper only ever obeys the
//! endpoint it was told to dial, which only Anubis's user can create.
//! - Unix: a socket in a fresh directory readable by the user alone.
//! - Windows: a named pipe created as the first and only instance of a
//!   random name, refusing remote clients.

use std::io;
use std::time::{Duration, Instant};

#[cfg(unix)]
pub type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type Stream = std::fs::File;

/// Helper side: opens the channel Anubis is listening on.
pub fn connect(endpoint: &str) -> io::Result<Stream> {
    #[cfg(unix)]
    {
        Stream::connect(endpoint)
    }
    #[cfg(windows)]
    {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(endpoint)
    }
}

/// Anubis side: the listening end, removed when dropped.
pub struct Listener {
    endpoint: String,
    #[cfg(unix)]
    inner: std::os::unix::net::UnixListener,
    #[cfg(unix)]
    dir: std::path::PathBuf,
    #[cfg(windows)]
    pipe: Option<isize>,
}

impl Listener {
    /// Creates an endpoint whose name includes `nonce`.
    pub fn bind(nonce: &str) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let dir = std::env::temp_dir().join(format!("anubis-{}-{nonce}", std::process::id()));
            std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
            let path = dir.join("helper.sock");
            let inner = std::os::unix::net::UnixListener::bind(&path)?;
            inner.set_nonblocking(true)?;
            Ok(Self {
                endpoint: path.to_string_lossy().into_owned(),
                inner,
                dir,
            })
        }
        #[cfg(windows)]
        {
            let endpoint = format!(r"\\.\pipe\anubis-{}-{nonce}", std::process::id());
            let pipe = windows::create_pipe(&endpoint)?;
            Ok(Self {
                endpoint,
                pipe: Some(pipe),
            })
        }
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Waits for the helper until `deadline`, or until `waiting` returns false
    /// (the launcher gave up).
    pub fn accept(
        &mut self,
        deadline: Instant,
        mut waiting: impl FnMut() -> bool,
    ) -> io::Result<Stream> {
        #[cfg(unix)]
        loop {
            match self.inner.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    return Ok(stream);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline || !waiting() {
                        return Err(io::ErrorKind::TimedOut.into());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        }
        #[cfg(windows)]
        {
            let pipe = self.pipe.take().ok_or(io::ErrorKind::NotConnected)?;
            windows::accept(pipe, &self.endpoint, deadline, &mut waiting)
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
        #[cfg(windows)]
        if let Some(pipe) = self.pipe.take() {
            windows::close(pipe);
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::sync::mpsc;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    pub fn create_pipe(name: &str) -> io::Result<isize> {
        let wide: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain([0])
            .collect();
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(handle as isize)
    }

    pub fn close(pipe: isize) {
        unsafe { CloseHandle(pipe as _) };
    }

    pub fn accept(
        pipe: isize,
        name: &str,
        deadline: Instant,
        waiting: &mut dyn FnMut() -> bool,
    ) -> io::Result<Stream> {
        let (tx, rx) = mpsc::channel();
        let waiter = std::thread::spawn(move || {
            let result = if unsafe { ConnectNamedPipe(pipe as _, std::ptr::null_mut()) } != 0 {
                Ok(())
            } else {
                match unsafe { GetLastError() } {
                    ERROR_PIPE_CONNECTED => Ok(()),
                    code => Err(io::Error::from_raw_os_error(code as i32)),
                }
            };
            let _ = tx.send(result);
        });
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ok(())) => {
                    let _ = waiter.join();
                    return Ok(unsafe { std::fs::File::from_raw_handle(pipe as _) });
                }
                Ok(Err(e)) => {
                    let _ = waiter.join();
                    close(pipe);
                    return Err(e);
                }
                Err(_) if Instant::now() >= deadline || !waiting() => {
                    // ConnectNamedPipe blocks: connect to ourselves to release it.
                    let _ = connect(name);
                    let _ = waiter.join();
                    close(pipe);
                    return Err(io::ErrorKind::TimedOut.into());
                }
                Err(_) => {}
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn a_client_reaches_the_listener_and_the_endpoint_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let mut listener = Listener::bind("test").unwrap();
        let dir = std::path::Path::new(listener.endpoint())
            .parent()
            .unwrap()
            .to_path_buf();
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);

        let endpoint = listener.endpoint().to_string();
        let client = std::thread::spawn(move || {
            let mut s = connect(&endpoint).unwrap();
            s.write_all(b"hello\n").unwrap();
        });
        let stream = listener
            .accept(Instant::now() + Duration::from_secs(5), || true)
            .unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");
        client.join().unwrap();

        drop(listener);
        assert!(!dir.exists(), "the endpoint is removed with the listener");
    }

    #[test]
    fn accept_gives_up_when_the_launcher_does() {
        let mut listener = Listener::bind("giveup").unwrap();
        let err = listener
            .accept(Instant::now() + Duration::from_secs(5), || false)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }
}

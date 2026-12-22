//! Anubis's side: starts the helper and sends it requests.

use std::io::{self, BufRead, BufReader, Write};
use std::time::{Duration, Instant};

use anubis_legit::checker::CheckEvent;

use crate::elevate::{self, LaunchError};
use crate::protocol::{self, Hello, Request, Response};
use crate::transport::{Listener, Stream};

/// Longest wait for the user to answer the prompt.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(300);
/// Time the helper gets to connect once the launcher is done.
const CONNECT_GRACE: Duration = Duration::from_secs(15);

/// A running helper, connected and checked.
pub struct Helper {
    reader: BufReader<Stream>,
    writer: Stream,
}

impl Helper {
    /// Starts the current executable as the helper with administrator
    /// rights, showing the system prompt with `prompt` where possible, and
    /// waits until it has connected. The executable must call
    /// [`crate::serve_from_args`] first thing in `main`.
    pub fn start(prompt: &str) -> Result<Self, LaunchError> {
        let failed = |e: io::Error| LaunchError::Failed(e.to_string());
        let exe = std::env::current_exe().map_err(failed)?;
        let token = random_hex(16).map_err(failed)?;
        let mut listener = Listener::bind(&random_hex(8).map_err(failed)?).map_err(failed)?;

        let args = [
            crate::HELPER_FLAG.to_string(),
            listener.endpoint().to_string(),
            token.clone(),
        ];
        let mut launch = elevate::launch(&exe, &args, prompt)?;

        let mut stopped: Option<Instant> = None;
        let stream = listener
            .accept(Instant::now() + PROMPT_TIMEOUT, || {
                launch.running()
                    || stopped.get_or_insert_with(Instant::now).elapsed() < CONNECT_GRACE
            })
            .map_err(|_| launch.failure())?;

        Self::handshake(stream, &token)
    }

    /// Checks the helper's greeting on a fresh connection.
    fn handshake(stream: Stream, token: &str) -> Result<Self, LaunchError> {
        let failed = |e: io::Error| LaunchError::Failed(e.to_string());
        let writer = stream.try_clone().map_err(failed)?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(failed)?;
        let hello: Hello = serde_json::from_str(&line)
            .map_err(|e| LaunchError::Failed(format!("unexpected greeting: {e}")))?;
        if hello.token != token {
            return Err(LaunchError::Failed(
                "the helper did not present the expected token".into(),
            ));
        }
        if hello.version != protocol::VERSION {
            return Err(LaunchError::Failed(format!(
                "helper protocol {} instead of {}",
                hello.version,
                protocol::VERSION
            )));
        }
        Ok(Self { reader, writer })
    }

    /// Sends one request and waits for its answer. An error means the
    /// helper is gone: start a new one.
    pub fn request(&mut self, request: &Request) -> io::Result<Response> {
        self.request_with_progress(request, |_| {})
    }

    /// Like [`Self::request`], passing on the progress events that come
    /// before the answer of a [`Request::Check`].
    pub fn request_with_progress(
        &mut self,
        request: &Request,
        mut on_event: impl FnMut(CheckEvent),
    ) -> io::Result<Response> {
        let mut line = serde_json::to_vec(request)?;
        line.push(b'\n');
        self.writer.write_all(&line)?;
        self.writer.flush()?;

        loop {
            let mut answer = String::new();
            if self.reader.read_line(&mut answer)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            match serde_json::from_str(&answer).map_err(io::Error::other)? {
                Response::Progress { event } => on_event(event),
                response => return Ok(response),
            }
        }
    }
}

/// Hexadecimal text from the system's secure random source.
fn random_hex(bytes: usize) -> io::Result<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(protocol::to_hex(&buf))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::protocol::ErrorCode;

    /// The helper side runs in a thread, without elevation: the requests
    /// travel over a real channel and are checked by the real handler.
    fn connected(token_sent: &'static str) -> Result<Helper, LaunchError> {
        let mut listener = Listener::bind(&random_hex(8).unwrap()).unwrap();
        let endpoint = listener.endpoint().to_string();
        std::thread::spawn(move || crate::serve::serve(&endpoint, token_sent));
        let stream = listener
            .accept(Instant::now() + Duration::from_secs(5), || true)
            .unwrap();
        Helper::handshake(stream, "secret")
    }

    #[test]
    fn requests_travel_to_the_helper_and_back() {
        let mut helper = connected("secret").unwrap();
        let refused = helper
            .request(&Request::Probe {
                path: "/etc/passwd".into(),
            })
            .unwrap();
        assert!(matches!(
            refused,
            Response::Error {
                code: ErrorCode::NotAllowed,
                ..
            }
        ));
        let misaligned = helper
            .request(&Request::Read {
                path: "/dev/null".into(),
                offset: 1,
                len: 4096,
            })
            .unwrap();
        assert!(matches!(
            misaligned,
            Response::Error {
                code: ErrorCode::BadRequest,
                ..
            }
        ));
    }

    #[test]
    fn a_helper_with_the_wrong_token_is_rejected() {
        assert!(matches!(connected("forged"), Err(LaunchError::Failed(_))));
    }
}

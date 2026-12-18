//! Starts the helper with administrator rights through the system prompt:
//! `osascript … with administrator privileges` on macOS, `pkexec` on
//! Linux, the UAC prompt (`runas`) on Windows. Already privileged, the
//! helper is started directly.

use std::path::Path;

/// Why the helper could not be started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The user cancelled the prompt or was not authorized.
    Denied,
    /// The prompt could not be shown or the helper failed to start.
    Failed(String),
}

/// A launch in progress: tells whether the helper may still connect.
pub struct Launch {
    #[cfg(unix)]
    child: Option<std::process::Child>,
    #[cfg(windows)]
    process: Option<isize>,
}

impl Launch {
    /// True while the launcher (or the helper itself) is running.
    pub fn running(&mut self) -> bool {
        #[cfg(unix)]
        {
            self.child
                .as_mut()
                .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
        }
        #[cfg(windows)]
        {
            self.process.is_some_and(windows::running)
        }
    }

    /// What went wrong, once the helper failed to connect.
    pub fn failure(&mut self) -> LaunchError {
        #[cfg(unix)]
        if let Some(Ok(Some(status))) = self.child.as_mut().map(|c| c.try_wait()) {
            // pkexec: 126 when the dialog is dismissed, 127 when not authorized.
            if cfg!(target_os = "linux") && matches!(status.code(), Some(126 | 127)) {
                return LaunchError::Denied;
            }
            return LaunchError::Failed(format!("the helper stopped ({status})"));
        }
        LaunchError::Failed("the helper did not connect".into())
    }
}

#[cfg(windows)]
impl Drop for Launch {
    fn drop(&mut self) {
        if let Some(p) = self.process.take() {
            windows::close(p);
        }
    }
}

/// Starts `exe args` with administrator rights. `prompt` explains why, where
/// the system lets the program say so (macOS).
pub fn launch(exe: &Path, args: &[String], prompt: &str) -> Result<Launch, LaunchError> {
    #[cfg(unix)]
    {
        if unsafe { libc::geteuid() } == 0 {
            let child = std::process::Command::new(exe)
                .args(args)
                .spawn()
                .map_err(|e| LaunchError::Failed(e.to_string()))?;
            return Ok(Launch { child: Some(child) });
        }
    }
    platform_launch(exe, args, prompt)
}

#[cfg(target_os = "macos")]
fn platform_launch(exe: &Path, args: &[String], prompt: &str) -> Result<Launch, LaunchError> {
    // do shell script waits for the command's output: send it nowhere and run
    // the helper in the background, so that osascript returns once authorized.
    let command = std::iter::once(exe.to_string_lossy().into_owned())
        .chain(args.iter().cloned())
        .map(|a| sh_quote(&a))
        .collect::<Vec<_>>()
        .join(" ");
    let script = format!(
        "do shell script \"{} >/dev/null 2>&1 &\" with prompt \"{}\" with administrator privileges",
        applescript_escape(&command),
        applescript_escape(prompt)
    );
    let out = std::process::Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| LaunchError::Failed(format!("osascript: {e}")))?;
    if out.status.success() {
        return Ok(Launch { child: None });
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    // -128: the user pressed Cancel.
    if stderr.contains("(-128)") {
        Err(LaunchError::Denied)
    } else {
        Err(LaunchError::Failed(stderr.trim().to_string()))
    }
}

#[cfg(target_os = "linux")]
fn platform_launch(exe: &Path, args: &[String], _prompt: &str) -> Result<Launch, LaunchError> {
    // pkexec needs an absolute path and asks through the desktop's polkit agent.
    let child = std::process::Command::new("pkexec")
        .arg(exe)
        .args(args)
        .spawn()
        .map_err(|e| {
            LaunchError::Failed(if e.kind() == std::io::ErrorKind::NotFound {
                "pkexec is not installed (package polkit)".to_string()
            } else {
                format!("pkexec: {e}")
            })
        })?;
    Ok(Launch { child: Some(child) })
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "linux"))))]
fn platform_launch(_exe: &Path, _args: &[String], _prompt: &str) -> Result<Launch, LaunchError> {
    Err(LaunchError::Failed(
        "unsupported platform: run Anubis as root".into(),
    ))
}

#[cfg(windows)]
fn platform_launch(exe: &Path, args: &[String], _prompt: &str) -> Result<Launch, LaunchError> {
    let process = windows::run_as(exe, args)?;
    Ok(Launch {
        process: Some(process),
    })
}

/// Quotes an argument for `sh`.
#[cfg(any(test, target_os = "macos"))]
fn sh_quote(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// Escapes text for an AppleScript string literal.
#[cfg(any(test, target_os = "macos"))]
fn applescript_escape(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', "\\\"")
}

/// Quotes an argument for the Windows command line (CommandLineToArgvW rules).
#[cfg(any(test, windows))]
fn windows_quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::GetExitCodeProcess;
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NO_CONSOLE, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    pub fn run_as(exe: &Path, args: &[String]) -> Result<isize, LaunchError> {
        let verb = wide("runas".as_ref());
        let file = wide(exe.as_os_str());
        let params: Vec<String> = args.iter().map(|a| windows_quote(a)).collect();
        let params = wide(params.join(" ").as_ref());
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_NO_CONSOLE;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = params.as_ptr();
        info.nShow = SW_HIDE;
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            return Err(match unsafe { GetLastError() } {
                ERROR_CANCELLED => LaunchError::Denied,
                code => {
                    LaunchError::Failed(std::io::Error::from_raw_os_error(code as i32).to_string())
                }
            });
        }
        if info.hProcess.is_null() {
            return Err(LaunchError::Failed("no process handle".into()));
        }
        Ok(info.hProcess as isize)
    }

    pub fn running(process: isize) -> bool {
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(process as _, &mut code) != 0 && code == STILL_ACTIVE as u32 }
    }

    pub fn close(process: isize) {
        unsafe { CloseHandle(process as _) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_and_applescript_quoting() {
        assert_eq!(
            sh_quote("/Applications/My App/anubis"),
            "'/Applications/My App/anubis'"
        );
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
        assert_eq!(applescript_escape(r#"say "hi" \o/"#), r#"say \"hi\" \\o/"#);
    }

    #[test]
    fn windows_quoting_follows_argv_rules() {
        assert_eq!(windows_quote("plain"), "plain");
        assert_eq!(
            windows_quote(r"C:\Program Files\Anubis\anubis.exe"),
            r#""C:\Program Files\Anubis\anubis.exe""#
        );
        assert_eq!(windows_quote(r#"a"b"#), r#""a\"b""#);
        assert_eq!(windows_quote(r"trailing\ "), r#""trailing\ ""#);
        assert_eq!(windows_quote(r"end\"), r"end\");
        assert_eq!(windows_quote(r"sp ace\"), r#""sp ace\\""#);
        assert_eq!(windows_quote(""), r#""""#);
    }
}

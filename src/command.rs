use crate::utils::split_script;
use std::io::Read;
use std::process::{Command as P, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Cmd {
    pub script: String,
    pub output: String,
    pub parts: Vec<String>,
}

impl Cmd {
    pub fn new(script: &str, output: &str) -> Cmd {
        Cmd { script: script.to_string(), output: output.to_string(), parts: split_script(script) }
    }
    pub fn app(&self) -> &str {
        self.parts.first().map(|s| s.as_str()).unwrap_or("")
    }
    pub fn is_app(&self, names: &[&str]) -> bool {
        names.contains(&self.app())
    }
    pub fn out_lower(&self) -> String {
        self.output.to_lowercase()
    }
}

/// Re-runs the script, capturing stdout+stderr combined (like thefuck's get_output).
pub fn run_capture(script: &str, timeout: u64) -> Option<String> {
    let capture_script = if let Some(rest) = script.strip_prefix("sudo ") {
        if !rest.trim_start().starts_with("-n ") {
            format!("sudo -n {}", rest)
        } else {
            script.to_string()
        }
    } else {
        script.to_string()
    };
    let mut child = P::new("bash")
        .args(["-c", "exec 2>&1; eval \"$1\"", "_", &capture_script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("LC_ALL", "C")
        .env("RF_RUNNING", "1")
        .env_remove("RF_HISTORY")
        .env_remove("RF_SHELL_ALIASES")
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(timeout) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return None,
        }
    }
    let buf = reader.join().ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

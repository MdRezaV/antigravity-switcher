use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::auth_file::expand_tilde;
use crate::models::ProcessStatus;

const GRACEFUL_TIMEOUT: Duration = Duration::from_secs(10);
const FORCE_TIMEOUT: Duration = Duration::from_secs(4);
const POLL_INTERVAL: Duration = Duration::from_millis(150);

/// Inspects currently running Antigravity desktop and standalone language_server processes.
pub fn detect_antigravity_processes() -> ProcessStatus {
    #[cfg(target_os = "linux")]
    {
        detect_linux_processes()
    }

    #[cfg(target_os = "macos")]
    {
        detect_macos_processes()
    }

    #[cfg(windows)]
    {
        detect_windows_processes()
    }
}

#[cfg(target_os = "linux")]
fn read_proc_cmdline(pid: u32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if raw.is_empty() {
        return None;
    }
    let parts = raw
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect::<Vec<_>>();
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

#[cfg(target_os = "linux")]
fn read_proc_uid(pid: u32) -> Option<u32> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse::<u32>().ok();
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn classify_linux_cmdline(args: &[String]) -> Option<LinuxProcKind> {
    let first = args.first()?;
    let basename = Path::new(first)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    // Never match our own switcher binary.
    if basename.contains("antigravity-switcher") {
        return None;
    }

    if basename == "antigravity-app" || basename == "antigravity" {
        let is_helper = args
            .iter()
            .skip(1)
            .any(|arg| arg.starts_with("--type=") || arg.starts_with("--import="));
        return if is_helper {
            Some(LinuxProcKind::Helper)
        } else {
            Some(LinuxProcKind::MainApp)
        };
    }

    if basename == "language_server" {
        let joined = args.join(" ");
        if joined.contains("--override_ide_name antigravity")
            || joined.contains("--app_data_dir antigravity")
        {
            return Some(LinuxProcKind::LanguageServer);
        }
    }

    None
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxProcKind {
    MainApp,
    Helper,
    LanguageServer,
}

#[cfg(target_os = "linux")]
fn scan_linux_processes() -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let self_pid = std::process::id();
    let current_uid = unsafe { libc::getuid() };

    let mut app_pids = Vec::new();
    let mut ls_pids = Vec::new();
    let mut helper_pids = Vec::new();

    let Ok(entries) = std::fs::read_dir("/proc") else {
        return (app_pids, ls_pids, helper_pids);
    };

    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if pid == self_pid {
            continue;
        }
        if read_proc_uid(pid) != Some(current_uid) {
            continue;
        }
        let Some(args) = read_proc_cmdline(pid) else {
            continue;
        };
        match classify_linux_cmdline(&args) {
            Some(LinuxProcKind::MainApp) => app_pids.push(pid),
            Some(LinuxProcKind::LanguageServer) => ls_pids.push(pid),
            Some(LinuxProcKind::Helper) => helper_pids.push(pid),
            None => {}
        }
    }

    app_pids.sort_unstable();
    ls_pids.sort_unstable();
    helper_pids.sort_unstable();
    (app_pids, ls_pids, helper_pids)
}

#[cfg(target_os = "linux")]
fn detect_linux_processes() -> ProcessStatus {
    let (app_pids, ls_pids, _) = scan_linux_processes();
    let total_count = app_pids.len() + ls_pids.len();
    ProcessStatus {
        running: total_count > 0,
        app_pids,
        language_server_pids: ls_pids,
        total_count,
    }
}

#[cfg(target_os = "macos")]
fn detect_macos_processes() -> ProcessStatus {
    let mut app_pids = Vec::new();
    if let Ok(output) = Command::new("ps").args(["xo", "pid=,comm="]).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if let Some((pid_str, comm)) = line.trim().split_once(' ') {
                    if comm.ends_with("/Antigravity.app/Contents/MacOS/Antigravity") {
                        if let Ok(pid) = pid_str.parse::<u32>() {
                            app_pids.push(pid);
                        }
                    }
                }
            }
        }
    }
    let total_count = app_pids.len();
    ProcessStatus {
        running: total_count > 0,
        app_pids,
        language_server_pids: Vec::new(),
        total_count,
    }
}

#[cfg(windows)]
fn detect_windows_processes() -> ProcessStatus {
    let mut app_pids = Vec::new();
    if let Ok(output) = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq Antigravity.exe", "/FO", "CSV", "/NH"])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                let cols: Vec<&str> = line.split(',').collect();
                if cols.len() >= 2 {
                    let pid_str = cols[1].trim().trim_matches('"');
                    if let Ok(pid) = pid_str.parse::<u32>() {
                        app_pids.push(pid);
                    }
                }
            }
        }
    }
    let total_count = app_pids.len();
    ProcessStatus {
        running: total_count > 0,
        app_pids,
        language_server_pids: Vec::new(),
        total_count,
    }
}

#[cfg(unix)]
fn send_signal(pids: &[u32], sig: libc::c_int) {
    for &pid in pids {
        unsafe {
            let _ = libc::kill(pid as libc::pid_t, sig);
        }
    }
}

#[cfg(target_os = "linux")]
fn clean_stale_singleton_locks() {
    let Some(config_dir) = dirs::config_dir() else {
        return;
    };
    let agy_dir = config_dir.join("Antigravity");
    for name in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
        let p = agy_dir.join(name);
        if p.symlink_metadata().is_ok() {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Closes Antigravity gracefully (SIGTERM) or forcefully (SIGKILL).
pub fn close_antigravity(force: bool) -> Result<ProcessStatus> {
    let initial = detect_antigravity_processes();
    if !initial.running {
        return Ok(initial);
    }

    #[cfg(target_os = "linux")]
    {
        let (app_pids, ls_pids, helper_pids) = scan_linux_processes();
        let primary: Vec<u32> = app_pids.iter().chain(ls_pids.iter()).copied().collect();

        if force {
            let all: Vec<u32> = primary.iter().chain(helper_pids.iter()).copied().collect();
            send_signal(&all, libc::SIGKILL);
            let deadline = Instant::now() + FORCE_TIMEOUT;
            while Instant::now() < deadline {
                if !detect_linux_processes().running {
                    break;
                }
                thread::sleep(POLL_INTERVAL);
            }
            clean_stale_singleton_locks();
        } else {
            send_signal(&primary, libc::SIGTERM);
            let deadline = Instant::now() + GRACEFUL_TIMEOUT;
            while Instant::now() < deadline {
                if !detect_linux_processes().running {
                    break;
                }
                thread::sleep(POLL_INTERVAL);
            }
        }

        let after = detect_linux_processes();
        if after.running {
            bail!(
                "Antigravity is still running ({} process(es)). Try Force Close or quit it manually.",
                after.total_count
            );
        }
        Ok(after)
    }

    #[cfg(target_os = "macos")]
    {
        if force {
            send_signal(&initial.app_pids, libc::SIGKILL);
        } else {
            let _ = Command::new("osascript")
                .args(["-e", "tell application \"Antigravity\" to quit"])
                .status();
            send_signal(&initial.app_pids, libc::SIGTERM);
        }
        let deadline = Instant::now() + if force { FORCE_TIMEOUT } else { GRACEFUL_TIMEOUT };
        while Instant::now() < deadline {
            if !detect_macos_processes().running {
                break;
            }
            thread::sleep(POLL_INTERVAL);
        }
        let after = detect_macos_processes();
        if after.running {
            bail!("Antigravity did not exit in time.");
        }
        Ok(after)
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        if force {
            cmd.arg("/F");
        }
        for pid in &initial.app_pids {
            cmd.args(["/PID", &pid.to_string()]);
        }
        let _ = cmd.status();
        let deadline = Instant::now() + if force { FORCE_TIMEOUT } else { GRACEFUL_TIMEOUT };
        while Instant::now() < deadline {
            if !detect_windows_processes().running {
                break;
            }
            thread::sleep(POLL_INTERVAL);
        }
        let after = detect_windows_processes();
        if after.running {
            bail!("Antigravity did not exit in time.");
        }
        Ok(after)
    }
}

/// Splits a simple command string respecting single and double quotes.
pub fn split_command_line(input: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// Launches Antigravity cleanly detached from Antigravity Switcher without leaving zombies.
pub fn launch_antigravity(launch_command: &str) -> Result<()> {
    let parts = split_command_line(launch_command.trim());
    let Some(program_raw) = parts.first() else {
        bail!("Launch command is empty. Set it in Settings.");
    };

    let program = expand_tilde(program_raw);

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Double-detach through sh: `sh` exits immediately and is reaped by `.status()`,
        // while the launched Antigravity process is reparented to init/systemd with zero zombies.
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg("\"$@\" </dev/null >/dev/null 2>&1 &")
            .arg("_")
            .arg(&program);
        if parts.len() > 1 {
            cmd.args(&parts[1..]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let status = cmd
            .status()
            .with_context(|| format!("Failed to launch Antigravity via `{}`", launch_command.trim()))?;
        if !status.success() {
            bail!("Launch helper exited with status {status} for `{}`", launch_command.trim());
        }
        return Ok(());
    }

    #[cfg(not(unix))]
    {
        let mut cmd = Command::new(&program);
        if parts.len() > 1 {
            cmd.args(&parts[1..]);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .with_context(|| format!("Failed to launch Antigravity via `{}`", launch_command.trim()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_commands() {
        assert_eq!(
            split_command_line("/usr/local/bin/antigravity --foo \"bar baz\""),
            vec![
                "/usr/local/bin/antigravity",
                "--foo",
                "bar baz"
            ]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn classifies_antigravity_processes_accurately() {
        assert_eq!(
            classify_linux_cmdline(&[
                "/opt/Antigravity-2.42.0/antigravity-app".into(),
                "--proxy-server=http://127.0.0.1:10908".into(),
            ]),
            Some(LinuxProcKind::MainApp)
        );
        assert_eq!(
            classify_linux_cmdline(&[
                "/opt/Antigravity-2.42.0/antigravity-app".into(),
                "--type=renderer".into(),
            ]),
            Some(LinuxProcKind::Helper)
        );
        assert_eq!(
            classify_linux_cmdline(&[
                "/opt/Antigravity-2.42.0/resources/bin/language_server".into(),
                "--standalone".into(),
                "--override_ide_name".into(),
                "antigravity".into(),
            ]),
            Some(LinuxProcKind::LanguageServer)
        );
        assert_eq!(
            classify_linux_cmdline(&["/usr/local/bin/antigravity-switcher".into()]),
            None
        );
    }
}

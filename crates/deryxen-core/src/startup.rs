//! Run at Windows sign-in through Windows Task Scheduler.
//!
//! Deryxen needs administrator rights for memory cleaning, and its manifest asks
//! Windows to elevate it. A registry Run entry or a Startup-folder shortcut would
//! therefore show a UAC prompt at every sign-in. Instead, Deryxen registers a
//! per-user logon task with the highest run level. Task Scheduler starts it in
//! the user's interactive session without a UAC prompt.

use std::path::Path;

/// Name of the task in Task Scheduler.
pub const TASK_NAME: &str = "Deryxen";

/// `CREATE_NO_WINDOW` for `CreateProcess`, so no console window flashes.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Task run string: quoted executable followed by `--minimized`.
pub fn autostart_command(exe_path: &Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

/// Arguments for `schtasks.exe /Create`.
///
/// `account` is `DOMAIN\name` or `MACHINE\name` from the current token. With
/// `/IT` the task uses an interactive token, so Windows does not store a
/// password and the task runs only while that account is signed in.
pub fn create_task_args(exe_path: &Path, account: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "/Create".into(),
        "/F".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/TR".into(),
        autostart_command(exe_path),
        "/SC".into(),
        "ONLOGON".into(),
        "/RL".into(),
        "HIGHEST".into(),
    ];
    if let Some(account) = account.filter(|a| !a.is_empty()) {
        args.push("/RU".into());
        args.push(account.to_string());
        args.push("/IT".into());
    }
    args
}

/// Arguments for `schtasks.exe /Delete`.
pub fn delete_task_args() -> Vec<String> {
    vec![
        "/Delete".into(),
        "/TN".into(),
        TASK_NAME.into(),
        "/F".into(),
    ]
}

/// Parse the account name from `whoami /user /fo csv /nh` output, for example
/// `"DESKTOP-1\Ada","S-1-5-21-..."` gives `DESKTOP-1\Ada`.
pub fn parse_whoami_account(csv_line: &str) -> Option<String> {
    let rest = csv_line.trim().strip_prefix('"')?;
    let end = rest.find('"')?;
    let account = &rest[..end];
    if account.is_empty() {
        None
    } else {
        Some(account.to_string())
    }
}

/// Enable or disable launch at sign-in for the current user.
pub fn apply_autostart(enabled: bool, exe_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::apply_autostart(enabled, exe_path)
    }
    #[cfg(not(windows))]
    {
        let _ = (enabled, exe_path);
        Err("Run at startup is only available on Windows.".to_string())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Output};

    fn run(args: &[String]) -> Result<Output, String> {
        Command::new("schtasks.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Could not start Task Scheduler command (schtasks.exe): {e}"))
    }

    fn error_text(output: &Output) -> String {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if !stderr.is_empty() {
            return stderr;
        }
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !stdout.is_empty() {
            return stdout;
        }
        format!("schtasks.exe stopped with {}", output.status)
    }

    fn current_account() -> Option<String> {
        let output = Command::new("whoami.exe")
            .args(["/user", "/fo", "csv", "/nh"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let account = parse_whoami_account(text.lines().next().unwrap_or(""));
        account.or_else(|| {
            let user = std::env::var("USERNAME").ok()?;
            let domain = std::env::var("USERDOMAIN").ok();
            Some(match domain {
                Some(d) if !d.is_empty() => format!("{d}\\{user}"),
                _ => user,
            })
        })
    }

    pub fn apply_autostart(enabled: bool, exe_path: &Path) -> Result<(), String> {
        if enabled {
            let account = current_account();
            let args = create_task_args(exe_path, account.as_deref());
            let output = run(&args)?;
            if output.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "Could not create the Deryxen sign-in task: {}",
                    error_text(&output)
                ))
            }
        } else {
            let output = run(&delete_task_args())?;
            if output.status.success() {
                return Ok(());
            }
            // Make sure the task is really absent before treating this as an error.
            let query_args = vec![
                "/Query".to_string(),
                "/TN".to_string(),
                TASK_NAME.to_string(),
            ];
            let query = run(&query_args)?;
            if query.status.success() {
                Err(format!(
                    "Could not remove the Deryxen sign-in task: {}",
                    error_text(&output)
                ))
            } else {
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_quoted_and_minimized() {
        let cmd = autostart_command(Path::new(r"C:\Program Files\Deryxen\Deryxen.exe"));
        assert_eq!(
            cmd,
            "\"C:\\Program Files\\Deryxen\\Deryxen.exe\" --minimized"
        );
    }

    #[test]
    fn create_args_target_current_user_at_logon_with_highest_level() {
        let args = create_task_args(
            Path::new(r"C:\Program Files\Deryxen\Deryxen.exe"),
            Some(r"DESKTOP-1\Ada"),
        );
        assert!(args.contains(&"/Create".to_string()));
        assert!(args.contains(&"/F".to_string()));
        assert!(args.windows(2).any(|w| w == ["/TN", TASK_NAME]));
        assert!(args.windows(2).any(|w| w
            == [
                "/TR",
                "\"C:\\Program Files\\Deryxen\\Deryxen.exe\" --minimized"
            ]));
        assert!(args.windows(2).any(|w| w == ["/SC", "ONLOGON"]));
        assert!(args.windows(2).any(|w| w == ["/RL", "HIGHEST"]));
        assert!(args.windows(2).any(|w| w == ["/RU", r"DESKTOP-1\Ada"]));
        assert!(args.contains(&"/IT".to_string()));
    }

    #[test]
    fn create_args_omit_account_when_unknown() {
        let args = create_task_args(Path::new(r"C:\Deryxen\Deryxen.exe"), None);
        assert!(!args.contains(&"/RU".to_string()));
        assert!(!args.contains(&"/IT".to_string()));
        assert!(args.windows(2).any(|w| w == ["/SC", "ONLOGON"]));
        assert!(args.windows(2).any(|w| w == ["/RL", "HIGHEST"]));
    }

    #[test]
    fn delete_args_remove_task_without_prompt() {
        let args = delete_task_args();
        assert!(args.windows(2).any(|w| w == ["/Delete", "/TN"]));
        assert!(args.contains(&TASK_NAME.to_string()));
        assert!(args.contains(&"/F".to_string()));
    }

    #[test]
    fn whoami_csv_is_parsed() {
        assert_eq!(
            parse_whoami_account("\"DESKTOP-1\\Ada\",\"S-1-5-21-1234-1001\""),
            Some("DESKTOP-1\\Ada".to_string())
        );
        assert_eq!(parse_whoami_account("not csv"), None);
        assert_eq!(parse_whoami_account("\"\""), None);
    }
}

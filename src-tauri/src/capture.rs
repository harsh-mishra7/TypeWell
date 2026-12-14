//! Reads the text the user selected, and writes text to the clipboard.
//! TypeWell only reads the selection at the moment the user presses the hotkey.

use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

fn missing_tool(tool: &str, package: &str) -> String {
    format!("TypeWell needs `{tool}` to read the selected text. Install it with: sudo apt install {package}")
}

/// Returns the currently selected text (the primary selection).
pub async fn selected_text() -> Result<String, String> {
    let (tool, package, args): (&str, &str, &[&str]) = if is_wayland() {
        ("wl-paste", "wl-clipboard", &["--primary", "--no-newline", "--type", "text"])
    } else {
        ("xclip", "xclip", &["-o", "-selection", "primary"])
    };
    let mut cmd = Command::new(tool);
    cmd.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let output = match tokio::time::timeout(Duration::from_secs(2), cmd.output()).await {
        Err(_) => return Err("Reading the selected text took too long. Try again.".into()),
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => return Err(missing_tool(tool, package)),
        Ok(Err(e)) => return Err(format!("Could not read the selected text: {e}")),
        Ok(Ok(o)) => o,
    };
    // A non-zero exit means nothing (or no text) is selected.
    if !output.status.success() {
        return Ok(String::new());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Puts `text` on the clipboard.
pub async fn copy(text: &str) -> Result<(), String> {
    let (tool, package, args): (&str, &str, &[&str]) = if is_wayland() {
        ("wl-copy", "wl-clipboard", &["--type", "text/plain;charset=utf-8"])
    } else {
        ("xclip", "xclip", &["-selection", "clipboard"])
    };
    let mut child = Command::new(tool)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                missing_tool(tool, package)
            } else {
                format!("Could not copy: {e}")
            }
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).await.map_err(|e| format!("Could not copy: {e}"))?;
    }
    let status = tokio::time::timeout(Duration::from_secs(2), child.wait())
        .await
        .map_err(|_| "Copying took too long.".to_string())?
        .map_err(|e| format!("Could not copy: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Could not copy the text to the clipboard.".into())
    }
}

/// Tries to paste the clipboard into the focused app. Only possible on X11 with xdotool.
pub async fn try_paste() -> bool {
    if is_wayland() {
        return false;
    }
    matches!(
        Command::new("xdotool").args(["key", "--clearmodifiers", "ctrl+v"]).status().await,
        Ok(s) if s.success()
    )
}

pub fn can_paste() -> bool {
    !is_wayland()
        && std::process::Command::new("xdotool")
            .arg("version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
}

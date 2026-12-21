//! Start at login, through an XDG autostart entry (`~/.config/autostart/typewell.desktop`).

use std::path::PathBuf;

fn entry_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("autostart").join("typewell.desktop"))
}

/// Quotes a path for the `Exec` line of a desktop entry.
fn exec_quote(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn entry(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=TypeWell\nComment=A writing coach that works in any app\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exec_quote(exe)
    )
}

/// Creates or removes the autostart entry so that it matches `enabled`.
/// Called at every start, so the entry follows the app if it moved.
pub fn sync(enabled: bool) -> Result<(), String> {
    let path = entry_path().ok_or("Could not find your config folder.")?;
    if enabled {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("Could not set up start at login: {e}"))?;
        }
        std::fs::write(&path, entry(&crate::hotkey::exe_path()))
            .map_err(|e| format!("Could not set up start at login: {e}"))
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Could not turn off start at login: {e}"))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_quoted_exec_line() {
        let text = entry("/opt/Type Well/type$well");
        assert!(text.contains("Exec=\"/opt/Type Well/type\\$well\"\n"));
        assert!(text.starts_with("[Desktop Entry]\nType=Application\n"));
    }
}

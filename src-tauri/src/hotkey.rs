//! Global hotkey on GNOME.
//!
//! GNOME 46 has no GlobalShortcuts portal, so TypeWell registers a GNOME custom keyboard
//! shortcut that runs `typewell --trigger`. The running app receives that through the
//! single-instance plugin. On other desktops the user binds the same command by hand.

use std::process::Command;

const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ITEM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/typewell/";

fn gsettings(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| format!("Could not run gsettings: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Writes `value` as a GVariant string, which is the form `gsettings set` expects.
fn variant(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// True when GNOME custom shortcuts are available on this desktop.
pub fn supported() -> bool {
    gsettings(&["get", LIST_SCHEMA, "custom-keybindings"]).is_ok()
}

/// Path of the program to run to start TypeWell.
pub fn exe_path() -> String {
    std::env::var("APPIMAGE")
        .ok()
        .or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "typewell".into())
}

/// The command a shortcut must run to trigger TypeWell.
pub fn trigger_command() -> String {
    format!("'{}' --trigger", exe_path().replace('\'', r"'\''"))
}

fn current_paths() -> Result<Vec<String>, String> {
    let raw = gsettings(&["get", LIST_SCHEMA, "custom-keybindings"])?;
    Ok(raw.split('\'').skip(1).step_by(2).map(str::to_string).collect())
}

/// Returns the name of another custom shortcut that already uses `binding`, if any.
fn conflict(binding: &str) -> Option<String> {
    for path in current_paths().ok()? {
        if path == PATH {
            continue;
        }
        let item = format!("{ITEM_SCHEMA}:{path}");
        if gsettings(&["get", &item, "binding"]).ok()?.trim_matches('\'') == binding {
            return gsettings(&["get", &item, "name"]).ok().map(|n| n.trim_matches('\'').to_string());
        }
    }
    None
}

/// Registers (or updates) the TypeWell shortcut. `binding` is in GNOME format.
pub fn register(binding: &str) -> Result<(), String> {
    if let Some(name) = conflict(binding) {
        return Err(format!("That hotkey is already used by the shortcut \"{name}\". Choose another one."));
    }
    let mut paths = current_paths()?;
    if !paths.iter().any(|p| p == PATH) {
        paths.push(PATH.to_string());
        let list = format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
        gsettings(&["set", LIST_SCHEMA, "custom-keybindings", &list])?;
    }
    let item = format!("{ITEM_SCHEMA}:{PATH}");
    gsettings(&["set", &item, "name", &variant("TypeWell: improve selected text")])?;
    gsettings(&["set", &item, "command", &variant(&trigger_command())])?;
    gsettings(&["set", &item, "binding", &variant(binding)])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_values_for_gsettings() {
        assert_eq!(variant("'/opt/type well/typewell' --trigger"), r#""'/opt/type well/typewell' --trigger""#);
        assert_eq!(variant(r#"a"b\c"#), r#""a\"b\\c""#);
    }
}

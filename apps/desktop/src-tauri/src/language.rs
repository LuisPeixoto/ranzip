//! The language macOS uses for what it draws itself in Ranzip: file dialogs and the menu of a text field (ADR-0089). The interface
//! writes its own words; this only sets the program's own language preference, the same one System Settings writes for an app.

use crate::ui_error::UiError;

/// The marker that says Ranzip wrote the preference, so "follow the system" never removes one a person set in System Settings.
const MARKER: &str = "RanzipSetLanguage";

/// The name macOS gives a language of the interface. Anything else is refused: only these words reach the command line.
fn apple_name(code: &str) -> Result<&'static str, UiError> {
    match code {
        "en" => Ok("en"),
        "pt-BR" => Ok("pt-BR"),
        "es" => Ok("es"),
        "zh-CN" => Ok("zh-Hans"),
        other => Err(UiError::message(format!("“{other}” is not a language of Ranzip."))),
    }
}

/// The `defaults` invocations that make the preference say this, given whether Ranzip wrote the one that is there.
fn commands(domain: &str, language: Option<&'static str>, ours: bool) -> Vec<Vec<String>> {
    let call = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    match language {
        Some(name) => vec![
            call(&["write", domain, "AppleLanguages", "-array", name]),
            call(&["write", domain, MARKER, "-bool", "true"]),
        ],
        None if ours => vec![call(&["delete", domain, "AppleLanguages"]), call(&["delete", domain, MARKER])],
        None => Vec::new(),
    }
}

/// True when this program runs from an app bundle. A development build shares no preferences with the installed app, and must not
/// write to them.
fn bundled() -> bool {
    std::env::current_exe().is_ok_and(|path| path.to_string_lossy().contains(".app/Contents/MacOS/"))
}

/// Set (or, with nothing, stop setting) the language of what macOS draws in Ranzip. It takes effect the next time Ranzip opens. Elsewhere
/// than on a bundled macOS app, it does nothing.
#[tauri::command]
pub async fn app_language_set(app: tauri::AppHandle, code: Option<String>) -> Result<(), UiError> {
    let language = code.as_deref().map(apple_name).transpose()?;
    if !cfg!(target_os = "macos") || !bundled() {
        return Ok(());
    }
    let domain = app.config().identifier.clone();
    tokio::task::spawn_blocking(move || {
        let defaults = |args: &[String]| std::process::Command::new("/usr/bin/defaults").args(args).output();
        let ours =
            defaults(&["read".to_string(), domain.clone(), MARKER.to_string()]).is_ok_and(|o| o.status.success());
        for args in commands(&domain, language, ours) {
            let done = defaults(&args).map_err(|e| UiError::message(e.to_string()))?;
            if !done.status.success() {
                return Err(UiError::message(String::from_utf8_lossy(&done.stderr).trim().to_string()));
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| UiError::message(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_languages_of_the_interface_are_named() {
        assert_eq!(apple_name("zh-CN").unwrap(), "zh-Hans");
        assert_eq!(apple_name("pt-BR").unwrap(), "pt-BR");
        for refused in ["", "fr", "en; rm -rf", "-array", "pt"] {
            assert!(apple_name(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn following_the_system_removes_only_what_ranzip_wrote() {
        assert!(commands("dev.ranzip.app", None, false).is_empty(), "a preference set elsewhere is left alone");
        let removed = commands("dev.ranzip.app", None, true);
        assert_eq!(removed[0], ["delete", "dev.ranzip.app", "AppleLanguages"]);
        assert_eq!(removed[1], ["delete", "dev.ranzip.app", "RanzipSetLanguage"]);
        let set = commands("dev.ranzip.app", Some("es"), false);
        assert_eq!(set[0], ["write", "dev.ranzip.app", "AppleLanguages", "-array", "es"]);
    }
}

//! The isolated preview of a new system's screens (ADR-0106): `ranzip-preview://localhost/<work>/<file>` (on Windows
//! `http://ranzip-preview.localhost/<work>/<file>`) serves one file of `docs/screens/` of a work's copy, and nothing else.
//!
//! What a model wrote is shown here, so it is treated as hostile. The path is checked part by part and links are never followed
//! (`ranzip_work::design::preview_file`); a page is checked again as it is when it is served; every answer carries a policy that runs
//! no script, fetches nothing from outside and sandboxes the document with no origin; and the frame that shows it is sandboxed too.
//! The protocol only reads: it has no way to call a command of the app.

use tauri::http::{Method, Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::state::AppState;

/// The scheme of the preview.
pub const SCHEME: &str = "ranzip-preview";

/// The answer to one request of the preview.
fn answer(status: StatusCode, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_SECURITY_POLICY, ranzip_work::design::PREVIEW_CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::REFERRER_POLICY, "no-referrer")
        .header("Cross-Origin-Resource-Policy", "same-site")
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

fn refused(status: StatusCode, why: &str) -> Response<Vec<u8>> {
    answer(status, "text/plain; charset=utf-8", why.as_bytes().to_vec())
}

/// `%XX` decoded, refusing what is not valid UTF-8 or names a control character. `+` stays as it is.
fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

/// The work and the file a path names: `/<work>/<file>`.
fn named(path: &str) -> Option<(ranzip_core::WorkId, String)> {
    let path = decoded(path)?;
    let rest = path.strip_prefix('/')?;
    let (work, file) = rest.split_once('/')?;
    Some((work.parse().ok()?, file.to_string()))
}

async fn serve<R: Runtime>(app: &tauri::AppHandle<R>, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    if request.method() != Method::GET {
        return refused(StatusCode::METHOD_NOT_ALLOWED, "The preview only reads.");
    }
    let Some((id, file)) = named(request.uri().path()) else {
        return refused(StatusCode::NOT_FOUND, "There is no such screen.");
    };
    let Some(state) = app.try_state::<AppState>() else {
        return refused(StatusCode::SERVICE_UNAVAILABLE, "Ranzip is starting.");
    };
    let Ok(services) = state.services() else {
        return refused(StatusCode::SERVICE_UNAVAILABLE, "Ranzip is not running.");
    };
    // Only the screens of a work that began with requirements and screens are served.
    let work = match services.work.get(id).await {
        Ok(work) => work,
        Err(ranzip_core::Error::Missing(_) | ranzip_core::Error::NotFound(_)) => {
            return refused(StatusCode::NOT_FOUND, "There is no such screen.");
        }
        // Anything else is a fault of Ranzip, not a missing screen: it is said as one, and kept for diagnosis.
        Err(e) => {
            tracing::warn!(work = %id, "the preview could not read the work: {e}");
            return refused(StatusCode::INTERNAL_SERVER_ERROR, "The screen could not be read.");
        }
    };
    if work.brief.is_none() || work.workspace.is_none() {
        return refused(StatusCode::NOT_FOUND, "There is no such screen.");
    }
    let root = services.work.workspace_dir(&work);
    // Reading files is off the thread that serves the screens.
    let read = tauri::async_runtime::spawn_blocking(move || ranzip_work::design::preview_file(&root, &file)).await;
    match read {
        Ok(Ok((bytes, mime))) => answer(StatusCode::OK, mime, bytes),
        Ok(Err(why)) => refused(StatusCode::FORBIDDEN, &why),
        Err(e) => {
            tracing::warn!(work = %id, "the preview's read stopped: {e}");
            refused(StatusCode::INTERNAL_SERVER_ERROR, "The screen could not be read.")
        }
    }
}

/// Answer a request of the preview, off the thread that asked.
pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        let response = serve(&app, &request).await;
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_names_a_work_and_a_file_and_nothing_hidden_in_its_encoding() {
        let id = ranzip_core::WorkId::new();
        let (work, file) = named(&format!("/{id}/parts/a%20b.html")).unwrap();
        assert_eq!((work, file.as_str()), (id, "parts/a b.html"));
        assert!(named("/not-an-id/index.html").is_none());
        assert!(named(&format!("/{id}")).is_none());
        assert!(named(&format!("/{id}/a%00.html")).is_none(), "a control character");
        assert!(named(&format!("/{id}/a%zz.html")).is_none(), "a broken escape");
        assert!(named(&format!("/{id}/a%ff.html")).is_none(), "not UTF-8");
        // `..` arrives decoded and is refused by the file check, which is tested in ranzip-work.
        assert_eq!(named(&format!("/{id}/%2e%2e/x.html")).unwrap().1, "../x.html");
    }

    #[test]
    fn every_answer_carries_the_policy_that_runs_nothing() {
        let response = refused(StatusCode::NOT_FOUND, "no");
        let csp = response.headers().get(header::CONTENT_SECURITY_POLICY).unwrap().to_str().unwrap();
        assert!(csp.contains("script-src 'none'") && csp.contains("sandbox"));
        assert_eq!(response.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
    }
}

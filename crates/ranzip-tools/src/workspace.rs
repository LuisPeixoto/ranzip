//! `workspace.list`, `workspace.read` and `workspace.write`: file tools confined to one folder.
//!
//! Two checks protect every call. First the grants: the execution must hold `read` or `write` on
//! `workspace:<relative path>`. Then the path: it must be relative, free of `..`, and — after following symbolic links —
//! still inside the workspace root. A tool that runs without a configured workspace refuses every call.

use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use ranzip_core::{
    Action, Grants, Image, MAX_IMAGE_BYTES, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec,
};
use serde_json::{Value, json};

/// Most bytes `workspace.read` returns; more is cut and marked.
pub const MAX_READ_BYTES: usize = 64 * 1024;
/// Most bytes `workspace.write` accepts.
pub const MAX_WRITE_BYTES: usize = 256 * 1024;
/// Largest file `workspace.edit` changes, and the largest it writes back.
pub const MAX_EDIT_BYTES: usize = 1024 * 1024;
/// Longest `old_string` or `new_string` of `workspace.edit`.
pub const MAX_EDIT_TEXT: usize = MAX_WRITE_BYTES;
/// Most entries `workspace.list` returns.
pub const MAX_LIST_ENTRIES: usize = 200;
/// Most lines `workspace.read` returns in one call when it is asked for a range of lines, and how many it returns when `lines` is left out.
pub const MAX_READ_LINES: usize = 2000;
/// How many lines a read of a range returns when it does not say.
pub const DEFAULT_READ_LINES: usize = 400;
/// Most bytes of a file looked through to count its lines: past this the total is not given.
pub const MAX_LINE_SCAN_BYTES: u64 = 32 * 1024 * 1024;
/// The furthest line or byte a read may start at.
pub const MAX_READ_START: u64 = 1 << 40;

/// Names Windows keeps for devices, with or without an extension (`CON.txt` is still the console). Besides the classic ones: the
/// zero forms, the console input and output handles and the superscript digits, which Windows reads as digits.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹",
    "COM²", "COM³", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²",
    "LPT³", "CONIN$", "CONOUT$",
];

/// Whether a name is written like the short form Windows invents for a long one (`PROGRA~1`, `RANZIP~1`, `NOTES~2.TXT`). On a
/// Windows volume that keeps short names, `RANZIP~1` is the same folder as `.ranzip`, which would walk around the reserved-name check; a
/// name written that way is refused on every system, so the rules do not depend on the volume.
fn looks_like_short_name(name: &str) -> bool {
    let (base, ext) = match name.split_once('.') {
        Some((base, ext)) => (base, Some(ext)),
        None => (name, None),
    };
    if ext.is_some_and(|e| e.len() > 3 || e.contains('.')) {
        return false;
    }
    let Some((prefix, digits)) = base.rsplit_once('~') else { return false };
    !prefix.is_empty()
        && !digits.is_empty()
        && prefix.len() + 1 + digits.len() <= 8
        && digits.bytes().all(|b| b.is_ascii_digit())
}

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

/// A path inside the workspace, checked as far as text alone can check it.
#[derive(Debug, PartialEq, Eq)]
pub struct RelativePath {
    parts: Vec<String>,
}

impl RelativePath {
    /// Check the text of a path. Refuses absolute paths, drive letters, `..`, backslashes, control characters and names
    /// Windows reserves, so the same rules hold on every operating system.
    pub fn parse(text: &str) -> Result<Self, ToolError> {
        if text.chars().any(|c| c.is_control()) {
            return Err(failed("The path contains control characters."));
        }
        if text.contains(['<', '>', '"', '|', '?', '*']) {
            return Err(failed("The path contains a character that Windows does not allow in names: < > \" | ? *."));
        }
        if text.contains('\\') || text.contains(':') {
            return Err(failed(
                "Use forward slashes and no drive letters: the path must be relative to the workspace.",
            ));
        }
        if text.starts_with('/') {
            return Err(failed("The path must be relative to the workspace, not absolute."));
        }
        let mut parts = Vec::new();
        for part in text.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(failed("The path may not go up with “..”.")),
                name => {
                    // Windows ignores spaces before the extension when it decides a name is a device: `CON .txt` is the console.
                    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
                    if RESERVED.contains(&stem.as_str()) {
                        return Err(failed(format!("“{name}” is a reserved name on Windows.")));
                    }
                    if looks_like_short_name(name) {
                        return Err(failed(format!(
                            "“{name}” is written like a short Windows name (PROGRA~1), which can stand for another file. Use the file's own name."
                        )));
                    }
                    if name.ends_with(' ') || name.ends_with('.') {
                        return Err(failed(format!(
                            "“{name}” ends with a space or a dot, which Windows does not allow."
                        )));
                    }
                    parts.push(name.to_string());
                }
            }
        }
        // Whatever the platform, never touch the folder that holds Ranzip's own state.
        // In any case: on macOS and Windows `.RANZIP` is the same folder as `.ranzip`.
        if parts.first().is_some_and(|first| first.eq_ignore_ascii_case(".ranzip")) {
            return Err(failed("The .ranzip folder is reserved."));
        }
        Ok(Self { parts })
    }

    /// True for the workspace root itself (`""` or `"."`).
    pub fn is_root(&self) -> bool {
        self.parts.is_empty()
    }

    /// The path with forward slashes, as used in permissions.
    pub fn display(&self) -> String {
        self.parts.join("/")
    }

    /// Whether it is a `.git` folder or inside one. What is written there, git runs or obeys the next time anybody uses the
    /// repository (hooks, `config`), so Ranzip writes nothing there. Compared as the file systems compare: without case, and
    /// without the characters macOS ignores in a name.
    pub fn in_git_folder(&self) -> bool {
        let ignored = |c: &char| !matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
        self.parts.iter().any(|part| part.chars().filter(ignored).collect::<String>().eq_ignore_ascii_case(".git"))
    }

    /// The permission name for this path.
    pub fn resource(&self) -> String {
        format!("workspace:{}", self.display())
    }

    pub(crate) fn join_onto(&self, root: &Path) -> PathBuf {
        self.parts.iter().fold(root.to_path_buf(), |path, part| path.join(part))
    }
}

fn root_of(ctx: &ToolContext) -> Result<PathBuf, ToolError> {
    let root =
        ctx.workspace_root.as_ref().ok_or_else(|| failed("No workspace folder is configured for this execution."))?;
    fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))
}

fn require(grants: &Grants, action: Action, path: &RelativePath) -> Result<(), ToolError> {
    let needed = Permission::new(action, path.resource());
    if grants.allows(&needed) { Ok(()) } else { Err(failed(format!("This execution has no permission to {needed}."))) }
}

/// Where `real` (a path under `root`, links already followed) is, written as the relative path the grants and the reserved names
/// speak of. A link can lead somewhere the text of the request does not say: the grant and the `.ranzip` reservation are about
/// the place the bytes are, so they are checked there too.
fn real_relative(root: &Path, real: &Path) -> Result<RelativePath, ToolError> {
    let inside = real.strip_prefix(root).map_err(|_| failed("That path leads outside the workspace."))?;
    let mut text = Vec::new();
    for part in inside.components() {
        let name = part.as_os_str().to_str().ok_or_else(|| failed("That path has a name Ranzip cannot read."))?;
        text.push(name);
    }
    RelativePath::parse(&text.join("/")).map_err(|e| match e {
        ToolError::Failed(why) => {
            failed(format!("That path leads, through a link, to a place that is off limits: {why}"))
        }
        other => other,
    })
}

/// A link inside the workspace may only lead where the same grant reaches: the place it leads to needs its own permission.
fn require_real(grants: &Grants, action: Action, asked: &RelativePath, real: &RelativePath) -> Result<(), ToolError> {
    if real == asked {
        return Ok(());
    }
    let needed = Permission::new(action, real.resource());
    if grants.allows(&needed) {
        Ok(())
    } else {
        Err(failed(format!(
            "{} leads, through a link, to {}, and this execution has no permission to {needed}.",
            asked.display(),
            real.display()
        )))
    }
}

/// How many more times the file system is asked when its answer could be passing.
const RETRIES: u32 = 5;

/// Ask the file system, and ask again a few times (31 ms at most) while the answer is one that `settled` does not accept.
///
/// On Windows, replacing a file by renaming over it is not instant for others: for a moment the name can be missing or refuse
/// access, and the file that was there is kept under `\$Extend\$Deleted` while a handle to it is open, so asking where it is can
/// answer with a place outside the workspace although the name never left it. A moment later the new file is there.
fn ask_again<T>(
    settled: impl Fn(&std::io::Result<T>) -> bool,
    mut ask: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut answer = ask();
    for attempt in 0..RETRIES {
        if settled(&answer) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1 << attempt));
        answer = ask();
    }
    answer
}

/// Where a file really is. An answer outside `root` (or none) is asked for again: a link that really leads outside, or a file that
/// is really not there, answers the same every time, and every answer that is used has passed the same check.
fn real_place(root: &Path, ask: impl FnMut() -> std::io::Result<PathBuf>) -> std::io::Result<PathBuf> {
    ask_again(|answer| matches!(answer, Ok(real) if real.starts_with(root)), ask)
}

/// Resolve an existing path and prove, after following links, that it is inside the root and that the place it leads to is
/// granted and not reserved.
fn resolve_existing(root: &Path, grants: &Grants, action: Action, path: &RelativePath) -> Result<PathBuf, ToolError> {
    let joined = path.join_onto(root);
    let real = real_place(root, || fs::canonicalize(&joined)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => failed(format!("There is no such file or folder: {}.", path.display())),
        _ => failed(format!("Cannot open {}: {e}", path.display())),
    })?;
    if !real.starts_with(root) {
        return Err(failed("That path leads outside the workspace."));
    }
    require_real(grants, action, path, &real_relative(root, &real)?)?;
    Ok(real)
}

/// The folder a new file would go into, proven to be inside the root even if some folders do not exist yet.
fn resolve_for_write(root: &Path, grants: &Grants, path: &RelativePath) -> Result<PathBuf, ToolError> {
    if path.is_root() {
        return Err(failed("Name a file, not the workspace folder."));
    }
    let target = path.join_onto(root);
    // The deepest ancestor that exists must resolve inside the root.
    let mut ancestor = target.parent().unwrap_or(root).to_path_buf();
    while !ancestor.exists() {
        ancestor = ancestor.parent().ok_or_else(|| failed("That path leads outside the workspace."))?.to_path_buf();
    }
    let real = fs::canonicalize(&ancestor).map_err(|e| failed(format!("Cannot use that location: {e}")))?;
    if !real.starts_with(root) {
        return Err(failed("That path leads outside the workspace."));
    }
    // Where the file would really be: the folder a link leads to, then what is left of the path. That place needs its own grant
    // and cannot be a reserved one.
    let rest = target.strip_prefix(&ancestor).map_err(|_| failed("That path leads outside the workspace."))?;
    let real_target = real_relative(root, &real.join(rest))?;
    if path.in_git_folder() || real_target.in_git_folder() {
        return Err(failed(
            "Ranzip does not write inside a .git folder: git would run or obey what is there. Use git itself for that.",
        ));
    }
    require_real(grants, Action::Write, path, &real_target)?;
    // Never write through a link that is already there: it could point anywhere.
    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            return Err(failed("The file is a symbolic link; Ranzip will not write through it."));
        }
        if meta.is_dir() {
            return Err(failed("That path is a folder."));
        }
    }
    Ok(target)
}

/// List a folder of the workspace.
pub fn list(root: &Path, grants: &Grants, path: &str) -> Result<Value, ToolError> {
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let path = RelativePath::parse(path)?;
    require(grants, Action::Read, &path)?;
    let folder = resolve_existing(&root, grants, Action::Read, &path)?;
    if !folder.is_dir() {
        return Err(failed(format!("{} is not a folder.", path.display())));
    }
    let mut entries: Vec<(String, bool, u64)> = fs::read_dir(&folder)
        .map_err(|e| failed(format!("Cannot list {}: {e}", path.display())))?
        .filter_map(Result::ok)
        .filter(|entry| !entry.file_name().to_string_lossy().eq_ignore_ascii_case(".ranzip"))
        .map(|entry| {
            let meta = entry.metadata().ok();
            (
                entry.file_name().to_string_lossy().into_owned(),
                meta.as_ref().is_some_and(|m| m.is_dir()),
                meta.map_or(0, |m| m.len()),
            )
        })
        .collect();
    entries.sort();
    let total = entries.len();
    let shown: Vec<Value> = entries
        .into_iter()
        .take(MAX_LIST_ENTRIES)
        .map(|(name, dir, size)| json!({ "name": name, "kind": if dir { "dir" } else { "file" }, "size": size }))
        .collect();
    Ok(json!({ "path": path.display(), "entries": shown, "total": total, "truncated": total > MAX_LIST_ENTRIES }))
}

/// What part of a file to read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadRange {
    /// Start at this byte (0 is the start of the file).
    pub offset: Option<u64>,
    /// Start at this line (1 is the first line).
    pub start_line: Option<u64>,
    /// How many lines to return from `start_line`.
    pub lines: Option<usize>,
}

impl ReadRange {
    /// The range a call's arguments ask for. A read that gives none starts at the beginning, as it always did.
    pub fn from_arguments(args: &Value) -> Result<Self, ToolError> {
        let number = |key: &str, max: u64| -> Result<Option<u64>, ToolError> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(value) => match value.as_u64() {
                    Some(n) if n <= max => Ok(Some(n)),
                    _ => Err(failed(format!("`{key}` must be a whole number from 0 to {max}."))),
                },
            }
        };
        let range = Self {
            offset: number("offset", MAX_READ_START)?,
            start_line: number("start_line", MAX_READ_START)?,
            lines: number("lines", MAX_READ_LINES as u64)?.map(|n| n as usize),
        };
        if range.start_line == Some(0) {
            return Err(failed("`start_line` counts from 1."));
        }
        if range.lines == Some(0) {
            return Err(failed("`lines` must be at least 1."));
        }
        if range.offset.is_some() && (range.start_line.is_some() || range.lines.is_some()) {
            return Err(failed("Ask for bytes with `offset`, or for lines with `start_line` and `lines`, not both."));
        }
        if range.lines.is_some() && range.start_line.is_none() {
            return Err(failed("`lines` needs `start_line`."));
        }
        Ok(range)
    }
}

/// Read a file of the workspace as text: its first [`MAX_READ_BYTES`].
pub fn read(root: &Path, grants: &Grants, path: &str) -> Result<Value, ToolError> {
    read_range(root, grants, path, ReadRange::default())
}

/// Look at an image file of the workspace (ADR-0107): the model is shown the picture itself, not its bytes as text. Only a PNG, JPEG,
/// WebP or GIF is taken, read from its own bytes, up to [`MAX_IMAGE_BYTES`]; the runtime checks it again and keeps it.
pub fn view_image(root: &Path, grants: &Grants, path: &str) -> Result<Value, ToolError> {
    use base64::Engine as _;
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let path = RelativePath::parse(path)?;
    require(grants, Action::Read, &path)?;
    let file = resolve_existing(&root, grants, Action::Read, &path)?;
    let cannot = |e: std::io::Error| failed(format!("Cannot read {}: {e}", path.display()));
    if !ask_again(Result::is_ok, || fs::metadata(&file)).map_err(cannot)?.is_file() {
        return Err(failed(format!("{} is not a file.", path.display())));
    }
    let opened = ask_again(Result::is_ok, || fs::File::open(&file)).map_err(cannot)?;
    let mut bytes = Vec::new();
    opened.take(MAX_IMAGE_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(cannot)?;
    let image = Image::read(bytes).map_err(|e| {
        failed(format!("{} cannot be shown: {}", path.display(), e.to_string().trim_start_matches("Invalid request: ")))
    })?;
    let (width, height) = image.size();
    let name = path.display().rsplit('/').next().unwrap_or_default().to_string();
    Ok(json!({
        "path": path.display(),
        "width": width,
        "height": height,
        "bytes": image.bytes().len(),
        "$images": [{"base64": base64::engine::general_purpose::STANDARD.encode(image.bytes()), "alt": name}],
    }))
}

/// Read part of a file of the workspace as text: from a byte, or a range of lines. A reply never holds more than [`MAX_READ_BYTES`]; when
/// there is more, it says where to go on (`next_offset`, or `next_line`).
pub fn read_range(root: &Path, grants: &Grants, path: &str, range: ReadRange) -> Result<Value, ToolError> {
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let path = RelativePath::parse(path)?;
    require(grants, Action::Read, &path)?;
    let file = resolve_existing(&root, grants, Action::Read, &path)?;
    let cannot = |e: std::io::Error| failed(format!("Cannot read {}: {e}", path.display()));
    if !ask_again(Result::is_ok, || fs::metadata(&file)).map_err(cannot)?.is_file() {
        return Err(failed(format!("{} is not a file.", path.display())));
    }
    // The size is the opened file's own, so it belongs to the bytes that are read even if the name is replaced meanwhile.
    let mut opened = ask_again(Result::is_ok, || fs::File::open(&file)).map_err(cannot)?;
    let size = opened.metadata().map(|m| m.len()).unwrap_or(0);
    if let Some(start_line) = range.start_line {
        return read_lines(opened, &path, size, start_line, range.lines.unwrap_or(DEFAULT_READ_LINES)).map_err(cannot);
    }
    let offset = range.offset.unwrap_or(0);
    if offset > size {
        return Err(failed(format!("{} has {size} bytes; it cannot be read from byte {offset}.", path.display())));
    }
    opened.seek(SeekFrom::Start(offset)).map_err(cannot)?;
    let mut buffer = Vec::new();
    opened.take(MAX_READ_BYTES as u64).read_to_end(&mut buffer).map_err(cannot)?;
    let end = offset + buffer.len() as u64;
    let mut reply = json!({
        "path": path.display(),
        "content": String::from_utf8_lossy(&buffer),
        "bytes": size,
        "truncated": end < size,
    });
    if range.offset.is_some() {
        reply["offset"] = json!(offset);
        if end < size {
            reply["next_offset"] = json!(end);
        }
    }
    Ok(reply)
}

/// Read one line into `line`, keeping at most [`MAX_READ_BYTES`] + 1 bytes of it, and return how long it really was (0 at the end of the file).
/// A file that is one endless line is read through in pieces and never held.
fn read_one_line(reader: &mut impl BufRead, line: &mut Vec<u8>) -> std::io::Result<usize> {
    line.clear();
    let (mut total, mut piece) = (0, Vec::new());
    loop {
        piece.clear();
        let n = reader.by_ref().take(MAX_READ_BYTES as u64).read_until(b'\n', &mut piece)?;
        if n == 0 {
            return Ok(total);
        }
        total += n;
        let room = (MAX_READ_BYTES + 1).saturating_sub(line.len());
        line.extend_from_slice(&piece[..piece.len().min(room)]);
        if piece.ends_with(b"\n") {
            return Ok(total);
        }
    }
}

/// Read `count` lines from `start_line` (1-based), at most [`MAX_READ_BYTES`] of them, and count the lines of the file when it is small
/// enough to look through.
fn read_lines(file: fs::File, path: &RelativePath, size: u64, start_line: u64, count: usize) -> std::io::Result<Value> {
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut number = 0u64;
    let mut text = String::new();
    let (mut first, mut last) = (None, 0u64);
    let mut next_line = None;
    let mut scanned = 0u64;
    let mut counted_all = true;
    loop {
        let n = read_one_line(&mut reader, &mut line)?;
        if n == 0 {
            break;
        }
        scanned += n as u64;
        number += 1;
        if number < start_line {
            if scanned > MAX_LINE_SCAN_BYTES {
                counted_all = false;
                break;
            }
            continue;
        }
        if next_line.is_some() {
            // The reply is full: keep counting only while the file is small.
            if scanned > MAX_LINE_SCAN_BYTES {
                counted_all = false;
                break;
            }
            continue;
        }
        let shown = &line[..line.len().min(MAX_READ_BYTES)];
        let cut = line.len() > MAX_READ_BYTES;
        if (number - start_line) as usize >= count || text.len() + shown.len() > MAX_READ_BYTES {
            next_line = Some(number);
            continue;
        }
        first.get_or_insert(number);
        last = number;
        text.push_str(&String::from_utf8_lossy(shown));
        if cut {
            text.push_str(" […]\n");
        }
    }
    let total = counted_all.then_some(number);
    let mut reply = json!({
        "path": path.display(),
        "content": text,
        "bytes": size,
        "start_line": first.unwrap_or(start_line),
        "end_line": if first.is_some() { json!(last) } else { Value::Null },
        "total_lines": total,
        "truncated": next_line.is_some(),
    });
    if let Some(next) = next_line {
        reply["next_line"] = json!(next);
    }
    Ok(reply)
}

/// Write (create or replace) a file of the workspace.
pub fn write(root: &Path, grants: &Grants, path: &str, content: &str) -> Result<Value, ToolError> {
    write_up_to(root, grants, path, content, MAX_WRITE_BYTES)
}

fn write_up_to(root: &Path, grants: &Grants, path: &str, content: &str, limit: usize) -> Result<Value, ToolError> {
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let path = RelativePath::parse(path)?;
    require(grants, Action::Write, &path)?;
    if content.len() > limit {
        return Err(failed(format!("The content is larger than {limit} bytes.")));
    }
    let target = resolve_for_write(&root, grants, &path)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| failed(format!("Cannot create the folder: {e}")))?;
        // Created folders could not be links, but check again: another process may have raced us.
        let real = fs::canonicalize(parent).map_err(|e| failed(format!("Cannot use that location: {e}")))?;
        if !real.starts_with(&root) {
            return Err(failed("That path leads outside the workspace."));
        }
    }
    // Write a temporary file next to the target and rename it, so a crash never leaves half a file. The file is created, never
    // opened: it must not exist (a link left at that name is not followed), and its name is the target's own plus a number nobody
    // can guess, so two files with the same stem never share one.
    let (temporary, mut file) =
        create_temporary(&target).map_err(|e| failed(format!("Cannot write {}: {e}", path.display())))?;
    if let Err(e) = file.write_all(content.as_bytes()).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temporary);
        return Err(failed(format!("Cannot write {}: {e}", path.display())));
    }
    drop(file);
    // A file that is replaced keeps its permissions (a script stays a script).
    if let Ok(meta) = fs::metadata(&target) {
        let _ = fs::set_permissions(&temporary, meta.permissions());
    }
    // Windows refuses to replace a file for the moment another program (a reader without delete sharing, a virus scanner) holds it.
    let in_use =
        |answer: &std::io::Result<()>| !matches!(answer, Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
    ask_again(in_use, || fs::rename(&temporary, &target)).map_err(|e| {
        let _ = fs::remove_file(&temporary);
        failed(format!("Cannot write {}: {e}", path.display()))
    })?;
    Ok(json!({ "path": path.display(), "bytes": content.len() }))
}

/// What `workspace.edit` is asked to do.
#[derive(Clone, Copy, Debug)]
pub struct Edit<'a> {
    /// The text to replace. It must be in the file exactly once, unless `replace_all` is set.
    pub old: &'a str,
    /// What takes its place.
    pub new: &'a str,
    /// Replace every place `old` is found.
    pub replace_all: bool,
}

/// Change a text file of the workspace by replacing text in it, and say what changed. The file must be UTF-8 text of at most
/// [`MAX_EDIT_BYTES`]; `old` must be in it exactly once, so a change never lands somewhere else than meant, unless every place is asked for.
pub fn edit(root: &Path, grants: &Grants, path: &str, change: Edit<'_>) -> Result<Value, ToolError> {
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let relative = RelativePath::parse(path)?;
    // Changing a file means reading it, so both are needed: a file nobody may read is not edited blind.
    require(grants, Action::Read, &relative)?;
    require(grants, Action::Write, &relative)?;
    if change.old.is_empty() {
        return Err(failed("`old_string` is empty: name the text to replace. To make a file, write it."));
    }
    if change.old == change.new {
        return Err(failed("`old_string` and `new_string` are the same, so nothing would change."));
    }
    if change.old.len() > MAX_EDIT_TEXT || change.new.len() > MAX_EDIT_TEXT {
        return Err(failed(format!("`old_string` and `new_string` are at most {MAX_EDIT_TEXT} bytes each.")));
    }
    let file = resolve_existing(&root, grants, Action::Read, &relative)?;
    resolve_existing(&root, grants, Action::Write, &relative)?;
    let cannot = |e: std::io::Error| failed(format!("Cannot read {}: {e}", relative.display()));
    // Asked before opening: Windows refuses to open a folder as a file, with an error that says nothing about it.
    if ask_again(Result::is_ok, || fs::metadata(&file)).map_err(cannot)?.is_dir() {
        return Err(failed(format!("{} is not a file.", relative.display())));
    }
    let opened = ask_again(Result::is_ok, || fs::File::open(&file)).map_err(cannot)?;
    let meta = opened.metadata().map_err(cannot)?;
    if !meta.is_file() {
        return Err(failed(format!("{} is not a file.", relative.display())));
    }
    if meta.len() > MAX_EDIT_BYTES as u64 {
        return Err(failed(format!(
            "{} is larger than {MAX_EDIT_BYTES} bytes, which is the most that is edited.",
            relative.display()
        )));
    }
    let mut bytes = Vec::new();
    opened.take(MAX_EDIT_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(cannot)?;
    let before = String::from_utf8(bytes)
        .map_err(|_| failed(format!("{} is not UTF-8 text, so it is not edited.", relative.display())))?;
    let found = before.matches(change.old).count();
    if found == 0 {
        return Err(failed(format!(
            "`old_string` is not in {}. Read the file again: it must match exactly, with the same spaces and line breaks.",
            relative.display()
        )));
    }
    if found > 1 && !change.replace_all {
        return Err(failed(format!(
            "`old_string` is in {} {found} times. Add the lines around it to say which one, or set `replace_all`.",
            relative.display()
        )));
    }
    let first = before.find(change.old).unwrap_or(0);
    let after = if change.replace_all {
        before.replace(change.old, change.new)
    } else {
        before.replacen(change.old, change.new, 1)
    };
    if after.len() > MAX_EDIT_BYTES {
        return Err(failed(format!("The file would be larger than {MAX_EDIT_BYTES} bytes after the change.")));
    }
    // Between reading and writing nobody else may have changed the file, or their change would be lost.
    let again = ask_again(Result::is_ok, || fs::read(&file)).map_err(cannot)?;
    if again != before.as_bytes() {
        return Err(failed(format!(
            "{} changed while it was being edited. Read it again and repeat the change.",
            relative.display()
        )));
    }
    write_up_to(&root, grants, path, &after, MAX_EDIT_BYTES)?;
    let line = before[..first].matches('\n').count() + 1;
    // A few lines around the first change, so the writer can see what the file looks like now.
    let changed_end = first + change.new.len();
    let from = after[..first].rmatch_indices('\n').nth(2).map_or(0, |(at, _)| at + 1);
    let to = after[changed_end..].match_indices('\n').nth(2).map_or(after.len(), |(at, _)| changed_end + at);
    let context: String = after[from..to].chars().take(1200).collect();
    Ok(json!({
        "path": relative.display(),
        "replacements": if change.replace_all { found } else { 1 },
        "line": line,
        "bytes": after.len(),
        "context": context,
    }))
}

/// Create a new, empty file next to `target` for the content to be written to before the rename. `create_new` fails on anything
/// already at that name, a symbolic link included, so it can never write through one.
fn create_temporary(target: &Path) -> std::io::Result<(PathBuf, fs::File)> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut last = None;
    for _ in 0..8 {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let unique =
            (nanos as u64) ^ COUNTER.fetch_add(1, Ordering::Relaxed).rotate_left(32) ^ u64::from(std::process::id());
        let temporary = target.with_file_name(format!(".{name}.ranzip-{unique:016x}.tmp"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free name for a temporary file")))
}

macro_rules! file_tool {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        pub struct $name {
            spec: ToolSpec,
        }
    };
}

file_tool!(ListTool, "The `workspace.list` tool.");
file_tool!(ReadTool, "The `workspace.read` tool.");
file_tool!(WriteTool, "The `workspace.write` tool.");
file_tool!(EditTool, "The `workspace.edit` tool.");
file_tool!(ViewImageTool, "The `image.view` tool.");

fn path_schema(extra: Option<(&str, Value)>) -> Value {
    let mut properties = json!({ "path": {"type": "string", "maxLength": 512, "description": "Relative to the workspace, with forward slashes"} });
    let mut required = vec!["path"];
    if let Some((name, schema)) = extra {
        properties[name] = schema;
        required.push(name);
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn read_schema() -> Value {
    let mut schema = path_schema(None);
    schema["properties"]["offset"] = json!({"type": "integer", "minimum": 0, "description": "Start at this byte"});
    schema["properties"]["start_line"] =
        json!({"type": "integer", "minimum": 1, "description": "Start at this line (the first is 1)"});
    schema["properties"]["lines"] = json!({"type": "integer", "minimum": 1, "maximum": MAX_READ_LINES, "description": "How many lines to return from start_line (400 if left out)"});
    schema
}

impl ListTool {
    /// A new tool.
    pub fn new() -> Self {
        let mut spec = ToolSpec::new(
            "workspace.list",
            "List files",
            "Lists the files and folders inside a folder of the workspace.",
            path_schema(None),
        );
        spec.annotations = ToolAnnotations::safe_read();
        Self { spec }
    }
}

impl ViewImageTool {
    /// A new tool.
    pub fn new() -> Self {
        let mut spec = ToolSpec::new(
            "image.view",
            "View image",
            "Shows you an image file of the workspace (PNG, JPEG, WebP or GIF, up to 5 MB): a screenshot, a logo, a picture the person attached (docs/sources/). If you cannot read images, you are told one was there.",
            path_schema(None),
        );
        spec.annotations = ToolAnnotations::safe_read();
        // The picture travels as base64 before the runtime takes it out of the value; the value itself stays small.
        spec.max_output_bytes = 8 * 1024 * 1024;
        Self { spec }
    }
}

impl ReadTool {
    /// A new tool.
    pub fn new() -> Self {
        let mut spec = ToolSpec::new(
            "workspace.read",
            "Read file",
            "Reads a text file of the workspace: the first 64 KiB, or from a byte `offset`, or `lines` lines from `start_line` (counted from 1, at most 2000). A reply says where to go on.",
            read_schema(),
        );
        spec.annotations = ToolAnnotations::safe_read();
        Self { spec }
    }
}

impl WriteTool {
    /// A new tool. Every call asks a person first.
    pub fn new() -> Self {
        let schema = path_schema(Some(("content", json!({"type": "string", "maxLength": MAX_WRITE_BYTES}))));
        let mut spec =
            ToolSpec::new("workspace.write", "Write file", "Creates or replaces a text file of the workspace.", schema);
        spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: true, open_world: false };
        spec.requires_approval = true;
        Self { spec }
    }
}

impl EditTool {
    /// A new tool. Every call asks a person first, unless the envelope of a piece of work covers it.
    pub fn new() -> Self {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "maxLength": 512, "description": "Relative to the workspace, with forward slashes"},
                "old_string": {"type": "string", "minLength": 1, "maxLength": MAX_EDIT_TEXT, "description": "The text to replace, exactly as it is in the file"},
                "new_string": {"type": "string", "maxLength": MAX_EDIT_TEXT, "description": "What takes its place"},
                "replace_all": {"type": "boolean", "description": "Replace every place old_string is found (otherwise it must be in the file once)"}
            },
            "required": ["path", "old_string", "new_string"],
            "additionalProperties": false
        });
        let mut spec = ToolSpec::new(
            "workspace.edit",
            "Edit file",
            "Changes a text file of the workspace by replacing a piece of text that is in it exactly once (or every one, with replace_all).",
            schema,
        );
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: false };
        spec.requires_approval = true;
        Self { spec }
    }
}

macro_rules! default_new {
    ($($name:ident),+) => { $(impl Default for $name { fn default() -> Self { Self::new() } })+ };
}
default_new!(ListTool, ReadTool, ViewImageTool, WriteTool, EditTool);

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or_default()
}

/// Run blocking file work off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ToolError> + Send + 'static,
) -> Result<T, ToolError> {
    tokio::task::spawn_blocking(work).await.map_err(|e| failed(format!("The file task failed: {e}")))?
}

#[async_trait]
impl Tool for ListTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (root, grants, path) = (root_of(ctx)?, ctx.grants.clone(), text(&args, "path").to_string());
        blocking(move || list(&root, &grants, &path)).await
    }
}

#[async_trait]
impl Tool for ReadTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (root, grants, path) = (root_of(ctx)?, ctx.grants.clone(), text(&args, "path").to_string());
        let range = ReadRange::from_arguments(&args)?;
        blocking(move || read_range(&root, &grants, &path, range)).await
    }
}

#[async_trait]
impl Tool for ViewImageTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (root, grants, path) = (root_of(ctx)?, ctx.grants.clone(), text(&args, "path").to_string());
        blocking(move || view_image(&root, &grants, &path)).await
    }
}

#[async_trait]
impl Tool for EditTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (root, grants) = (root_of(ctx)?, ctx.grants.clone());
        let (path, old, new) = (
            text(&args, "path").to_string(),
            text(&args, "old_string").to_string(),
            text(&args, "new_string").to_string(),
        );
        let replace_all = args.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
        blocking(move || edit(&root, &grants, &path, Edit { old: &old, new: &new, replace_all })).await
    }
}

#[async_trait]
impl Tool for WriteTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (root, grants) = (root_of(ctx)?, ctx.grants.clone());
        let (path, content) = (text(&args, "path").to_string(), text(&args, "content").to_string());
        blocking(move || write(&root, &grants, &path, &content)).await
    }
}

#[cfg(test)]
mod tests {
    use ranzip_core::{ExecutionId, TenantId, ToolCallId};

    use super::*;

    fn grants() -> Grants {
        Grants::none()
            .with(Permission::new(Action::Read, "workspace:*"))
            .with(Permission::new(Action::Write, "workspace:*"))
    }

    fn message(result: Result<Value, ToolError>) -> String {
        match result.unwrap_err() {
            ToolError::Failed(text) | ToolError::Retryable(text) => text,
        }
    }

    #[test]
    fn paths_that_could_escape_are_refused_before_touching_the_disk() {
        for bad in [
            "/etc/passwd",
            "../secret",
            "a/../../secret",
            "a/..",
            "C:/Windows",
            "c:\\x",
            "a\\b",
            "//server/share",
            "dir/CON",
            "nul.txt",
            "trailing.",
            "name ",
            ".ranzip/state",
            ".RANZIP/state",
            ".Ranzip",
            "./.rAnZiP/x",
            "a\0b",
            "line\nbreak",
            // Ways of writing "up" or "root" that other systems read as one.
            "a/./../../x",
            "..//x",
            "a/b/../../..",
            "x:stream",
            "COM1.txt",
            "Prn",
            "aux.tar.gz",
            "\\\\server\\share\\f",
            "/",
            "\u{7f}",
            "tab\there",
            "...",
            // The device names and forms an earlier version let through.
            "COM0",
            "lpt0.txt",
            "CONIN$",
            "conout$.log",
            "COM\u{b9}",
            "lpt\u{b2}.txt",
            "CON .txt",
            "nul  ",
            // Characters Windows refuses in a name, and short names that stand for another file.
            "a<b",
            "a>b",
            "a\"b",
            "a|b",
            "a?b",
            "a*b",
            "RANZIP~1",
            "ranzip~1",
            "docs/RANZIP~1/state",
            "PROGRA~1",
            "NOTES~2.TXT",
            "a~12345",
        ] {
            assert!(RelativePath::parse(bad).is_err(), "{bad:?} should be refused");
        }
        for good in [
            "",
            ".",
            "a.txt",
            "./a/./b.txt",
            "docs/ünïcode.md",
            "a//b",
            ".hidden",
            "data.v1/x",
            "a/.ranzip",
            "%2e%2e/x",
            "console.txt",
            "a..b/c",
            "COM10",
            "com.txt",
            "conin",
            "report~final.md",
            "backup~12345678.txt",
            "a~1.tar.gz",
            "~1",
            "x~y",
            "ünï~1d",
        ] {
            assert!(RelativePath::parse(good).is_ok(), "{good:?} should be accepted");
        }
    }

    #[test]
    fn paths_are_normalised_for_permissions() {
        assert_eq!(RelativePath::parse("./a//b/./c.txt").unwrap().resource(), "workspace:a/b/c.txt");
        assert!(RelativePath::parse(".").unwrap().is_root());
    }

    #[test]
    fn write_then_read_then_list_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let written = write(dir.path(), &grants(), "notes/today.txt", "héllo").unwrap();
        assert_eq!(written, json!({"path": "notes/today.txt", "bytes": 6}));
        let read = read(dir.path(), &grants(), "notes/today.txt").unwrap();
        assert_eq!((read["content"].as_str(), read["truncated"].as_bool()), (Some("héllo"), Some(false)));
        let listed = list(dir.path(), &grants(), "notes").unwrap();
        assert_eq!(listed["entries"], json!([{"name": "today.txt", "kind": "file", "size": 6}]));
        let root = list(dir.path(), &grants(), ".").unwrap();
        assert_eq!(root["entries"], json!([{"name": "notes", "kind": "dir", "size": root["entries"][0]["size"]}]));
        assert!(fs::read_dir(dir.path().join("notes")).unwrap().count() == 1, "no temporary file is left behind");
    }

    #[test]
    fn an_image_of_the_workspace_is_shown_and_what_is_not_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("logo.png"), ranzip_core::sample_png()).unwrap();
        fs::write(dir.path().join("fake.png"), "<svg onload=alert(1)/>").unwrap();
        let shown = view_image(dir.path(), &grants(), "logo.png").unwrap();
        assert_eq!((shown["width"].as_u64(), shown["height"].as_u64()), (Some(1), Some(1)));
        assert_eq!(shown["$images"][0]["alt"], "logo.png");
        assert!(message(view_image(dir.path(), &grants(), "fake.png")).contains("cannot be shown"));
        assert!(message(view_image(dir.path(), &grants(), "../logo.png")).to_lowercase().contains("path"));
        assert!(message(view_image(dir.path(), &grants(), "missing.png")).contains("no such file"));
        assert!(view_image(dir.path(), &Grants::none(), "logo.png").is_err(), "reading needs a grant");
    }

    #[test]
    fn an_image_larger_than_allowed_is_refused_without_being_read_whole() {
        let dir = tempfile::tempdir().unwrap();
        let mut big = ranzip_core::sample_png();
        big.resize(MAX_IMAGE_BYTES + 10, 0);
        fs::write(dir.path().join("big.png"), big).unwrap();
        assert!(message(view_image(dir.path(), &grants(), "big.png")).contains("MB"));
    }

    #[test]
    fn nothing_is_written_inside_a_git_folder_where_git_would_run_it() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".git/hooks")).unwrap();
        fs::create_dir_all(dir.path().join("sub/.git")).unwrap();
        for bad in
            [".git/hooks/pre-commit", ".git/config", ".GIT/config", "sub/.git/config", ".g\u{200c}it/config", ".git"]
        {
            let refused = message(write(dir.path(), &grants(), bad, "#!/bin/sh\necho planted"));
            assert!(refused.contains(".git") || refused.contains("folder"), "{bad}: {refused}");
        }
        assert!(fs::read_dir(dir.path().join(".git/hooks")).unwrap().next().is_none(), "nothing was written");
        // Reading stays possible, and files that only look alike are ordinary files.
        fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main").unwrap();
        assert!(read(dir.path(), &grants(), ".git/HEAD").is_ok());
        write(dir.path(), &grants(), ".gitignore", "target").unwrap();
        write(dir.path(), &grants(), ".github/workflows/ci.yml", "on: push").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join(".git/hooks"), dir.path().join("tools")).unwrap();
            let through = message(write(dir.path(), &grants(), "tools/pre-commit", "planted"));
            assert!(through.contains(".git"), "{through}");
        }
    }

    #[test]
    fn overwriting_replaces_the_content() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &grants(), "a.txt", "one").unwrap();
        write(dir.path(), &grants(), "a.txt", "two").unwrap();
        assert_eq!(read(dir.path(), &grants(), "a.txt").unwrap()["content"], "two");
    }

    #[test]
    fn nothing_works_without_a_grant_for_that_exact_path() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "x").unwrap();
        assert!(message(read(dir.path(), &Grants::none(), "a.txt")).contains("no permission"));
        let only_docs = Grants::none().with(Permission::new(Action::Read, "workspace:docs/*"));
        assert!(message(read(dir.path(), &only_docs, "a.txt")).contains("no permission to read workspace:a.txt"));
        let read_only = Grants::none().with(Permission::new(Action::Read, "workspace:*"));
        assert!(message(write(dir.path(), &read_only, "a.txt", "y")).contains("no permission to write"));
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "x", "untouched");
    }

    #[test]
    fn a_grant_for_a_subfolder_is_enough_inside_it_and_not_outside() {
        let dir = tempfile::tempdir().unwrap();
        let docs = Grants::none().with(Permission::new(Action::Write, "workspace:docs/*"));
        write(dir.path(), &docs, "docs/a.md", "ok").unwrap();
        assert!(write(dir.path(), &docs, "other/a.md", "no").is_err());
        assert!(!dir.path().join("other").exists());
    }

    #[test]
    fn missing_files_and_wrong_kinds_get_clear_messages() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("folder")).unwrap();
        fs::write(dir.path().join("file.txt"), "x").unwrap();
        assert!(message(read(dir.path(), &grants(), "nope.txt")).contains("There is no such file"));
        assert!(message(read(dir.path(), &grants(), "folder")).contains("is not a file"));
        assert!(message(list(dir.path(), &grants(), "file.txt")).contains("is not a folder"));
        assert!(message(write(dir.path(), &grants(), "folder", "x")).contains("folder"));
        assert!(message(write(dir.path(), &grants(), "", "x")).contains("Name a file"));
    }

    #[test]
    fn size_limits_hold() {
        let dir = tempfile::tempdir().unwrap();
        let big = "x".repeat(MAX_WRITE_BYTES + 1);
        assert!(message(write(dir.path(), &grants(), "big.txt", &big)).contains("larger than"));
        fs::write(dir.path().join("long.txt"), "y".repeat(MAX_READ_BYTES + 500)).unwrap();
        let read = read(dir.path(), &grants(), "long.txt").unwrap();
        assert_eq!(read["content"].as_str().unwrap().len(), MAX_READ_BYTES);
        assert_eq!(read["truncated"], true);
        for n in 0..(MAX_LIST_ENTRIES + 5) {
            fs::write(dir.path().join(format!("f{n:04}.txt")), "").unwrap();
        }
        let listed = list(dir.path(), &grants(), ".").unwrap();
        assert_eq!(listed["entries"].as_array().unwrap().len(), MAX_LIST_ENTRIES);
        assert_eq!(listed["truncated"], true);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_points_outside_is_not_followed() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), "top secret").unwrap();
        let dir = tempfile::tempdir().unwrap();
        symlink(outside.path().join("secret.txt"), dir.path().join("link.txt")).unwrap();
        symlink(outside.path(), dir.path().join("folder-link")).unwrap();

        assert!(message(read(dir.path(), &grants(), "link.txt")).contains("outside the workspace"));
        assert!(message(read(dir.path(), &grants(), "folder-link/secret.txt")).contains("outside the workspace"));
        assert!(message(list(dir.path(), &grants(), "folder-link")).contains("outside the workspace"));
        assert!(message(write(dir.path(), &grants(), "folder-link/new.txt", "x")).contains("outside the workspace"));
        assert!(message(write(dir.path(), &grants(), "link.txt", "overwritten")).contains("symbolic link"));
        assert_eq!(fs::read_to_string(outside.path().join("secret.txt")).unwrap(), "top secret");
        assert!(!outside.path().join("new.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_stays_inside_is_fine_to_read() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("real.txt"), "inside").unwrap();
        symlink(dir.path().join("real.txt"), dir.path().join("alias.txt")).unwrap();
        assert_eq!(read(dir.path(), &grants(), "alias.txt").unwrap()["content"], "inside");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_workspace_cannot_lead_past_the_grant() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("docs")).unwrap();
        fs::create_dir_all(dir.path().join("private")).unwrap();
        fs::write(dir.path().join("private/notes.txt"), "classified").unwrap();
        symlink("../private/notes.txt", dir.path().join("docs/l")).unwrap();
        symlink("../private", dir.path().join("docs/dir")).unwrap();

        let docs = Grants::none()
            .with(Permission::new(Action::Read, "workspace:docs/*"))
            .with(Permission::new(Action::Write, "workspace:docs/*"));
        // The grant is for docs/*; the link leads to private/notes.txt, which it does not cover.
        let error = message(read(dir.path(), &docs, "docs/l"));
        assert!(error.contains("leads, through a link, to private/notes.txt"), "{error}");
        assert!(message(read(dir.path(), &docs, "docs/dir/notes.txt")).contains("through a link"));
        assert!(message(list(dir.path(), &docs, "docs/dir")).contains("through a link"));
        assert!(message(write(dir.path(), &docs, "docs/dir/new.txt", "x")).contains("through a link"));
        assert!(message(write(dir.path(), &docs, "docs/dir/notes.txt", "x")).contains("through a link"));
        assert!(!dir.path().join("private/new.txt").exists());
        assert_eq!(fs::read_to_string(dir.path().join("private/notes.txt")).unwrap(), "classified");

        // A grant for the place the link leads to is a grant for the link.
        let both = docs
            .clone()
            .with(Permission::new(Action::Read, "workspace:private/*"))
            .with(Permission::new(Action::Write, "workspace:private/*"));
        assert_eq!(read(dir.path(), &both, "docs/l").unwrap()["content"], "classified");
        write(dir.path(), &both, "docs/dir/new.txt", "ok").unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("private/new.txt")).unwrap(), "ok");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_cannot_reach_the_reserved_folder() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".ranzip")).unwrap();
        fs::write(dir.path().join(".ranzip/state"), "internal").unwrap();
        symlink(".ranzip", dir.path().join("x")).unwrap();
        symlink(".ranzip/state", dir.path().join("y")).unwrap();
        // Even with a grant for everything: the folder is reserved wherever the request says it is.
        for path in ["x/state", "y"] {
            let error = message(read(dir.path(), &grants(), path));
            assert!(error.contains("off limits") && error.contains("reserved"), "{path}: {error}");
        }
        assert!(message(list(dir.path(), &grants(), "x")).contains("off limits"));
        assert!(message(write(dir.path(), &grants(), "x/new", "x")).contains("off limits"));
        assert!(!dir.path().join(".ranzip/new").exists());
    }

    #[test]
    fn a_listing_hides_the_reserved_folder_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".Ranzip"), "x").unwrap();
        fs::write(dir.path().join("a.txt"), "x").unwrap();
        let listed = list(dir.path(), &grants(), ".").unwrap();
        let names: Vec<&str> =
            listed["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["a.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_write_never_goes_through_a_link_left_at_the_temporary_name() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.txt");
        fs::write(&victim, "untouched").unwrap();
        let dir = tempfile::tempdir().unwrap();
        // The names an older version used for its temporary file: a link there pointed the write at the victim.
        let old_name = format!("a.ranzip-{}.tmp", std::process::id());
        symlink(&victim, dir.path().join(old_name)).unwrap();
        write(dir.path(), &grants(), "a.txt", "mine").unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "mine");
        assert_eq!(fs::read_to_string(&victim).unwrap(), "untouched");
    }

    #[test]
    fn files_that_share_a_stem_never_share_a_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::sync::Arc::new(dir.path().to_path_buf());
        let writers: Vec<_> = (0..8)
            .map(|n| {
                let root = root.clone();
                std::thread::spawn(move || -> Result<(), String> {
                    let (name, body) = if n % 2 == 0 { ("a.txt", "text") } else { ("a.md", "markdown") };
                    for round in 0..40 {
                        write(&root, &grants(), name, body).map_err(|e| format!("write {name} #{round}: {e:?}"))?;
                        let got = read(&root, &grants(), name).map_err(|e| format!("read {name} #{round}: {e:?}"))?;
                        if got["content"] != body {
                            return Err(format!("{name} #{round} held {}", got["content"]));
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        // Every thread is waited for before anything is asserted, so the folder is not removed under the ones still working (which would
        // hide the first failure behind others).
        let failures: Vec<String> =
            writers.into_iter().filter_map(|writer| writer.join().expect("a writer panicked").err()).collect();
        assert!(failures.is_empty(), "{failures:#?}");
        let mut left: Vec<String> =
            fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["a.md", "a.txt"], "no temporary file is left behind");
    }

    #[test]
    fn a_files_place_is_asked_for_again_until_the_answer_is_good_and_not_for_ever() {
        use std::io::{Error, ErrorKind};
        let root = Path::new("/ws");
        // The answers in order; the last one repeats.
        let answers = |script: &[Result<&str, ErrorKind>]| {
            let mut asked = 0;
            let got = real_place(root, || {
                let answer = script[asked.min(script.len() - 1)];
                asked += 1;
                answer.map(PathBuf::from).map_err(Error::from)
            });
            (got.map_err(|e| e.kind()), asked)
        };
        let (inside, outside) = (Ok("/ws/a.txt"), Ok("/$Extend/$Deleted/0001"));
        let there = Ok(PathBuf::from("/ws/a.txt"));
        let tries = 1 + RETRIES as usize;
        // A file being replaced answers outside, refused or missing for a moment, then where it should be.
        assert_eq!(answers(&[outside, outside, inside]), (there.clone(), 3));
        assert_eq!(answers(&[Err(ErrorKind::PermissionDenied), inside]), (there.clone(), 2));
        assert_eq!(answers(&[Err(ErrorKind::NotFound), inside]), (there.clone(), 2));
        // A link that really leads outside, and a file that is really not there, are the same after the last try.
        assert_eq!(answers(&[outside]), (Ok(PathBuf::from("/$Extend/$Deleted/0001")), tries));
        assert_eq!(answers(&[Err(ErrorKind::NotFound)]), (Err(ErrorKind::NotFound), tries));
        // A good answer is asked for once.
        assert_eq!(answers(&[inside]), (there, 1));
    }

    #[test]
    fn a_temporary_file_is_new_and_has_a_name_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("a.txt");
        let (first, _f1) = create_temporary(&target).unwrap();
        let (second, _f2) = create_temporary(&target).unwrap();
        assert_ne!(first, second);
        assert_eq!(first.parent(), Some(dir.path()));
        assert!(first.file_name().unwrap().to_string_lossy().starts_with(".a.txt.ranzip-"));
    }

    #[tokio::test]
    async fn without_a_workspace_every_call_is_refused() {
        let ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("c".into()),
            grants: grants(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: None,
            conversation: None,
            agent: None,
            host: None,
        };
        let error = ReadTool::new().call(&ctx, json!({"path": "a.txt"})).await.unwrap_err();
        assert!(matches!(error, ToolError::Failed(text) if text.contains("No workspace folder")));
    }

    #[tokio::test]
    async fn the_tools_work_through_the_trait() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("c".into()),
            grants: grants(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(dir.path().to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        };
        WriteTool::new().call(&ctx, json!({"path": "x.txt", "content": "hi"})).await.unwrap();
        assert_eq!(ReadTool::new().call(&ctx, json!({"path": "x.txt"})).await.unwrap()["content"], "hi");
        assert_eq!(ListTool::new().call(&ctx, json!({"path": "."})).await.unwrap()["total"], 1);
        assert!(WriteTool::new().spec().requires_approval);
    }

    fn numbered(count: usize) -> String {
        (1..=count).map(|n| format!("line {n}\n")).collect()
    }

    fn lines(dir: &Path, start_line: u64, lines: Option<usize>) -> Value {
        let range = ReadRange { start_line: Some(start_line), lines, ..ReadRange::default() };
        read_range(dir, &grants(), "code.txt", range).unwrap()
    }

    #[test]
    fn a_file_larger_than_one_reply_is_read_on_by_its_byte() {
        let dir = tempfile::tempdir().unwrap();
        let body: String = (0..150_000).map(|n| char::from(b'a' + (n % 26) as u8)).collect();
        fs::write(dir.path().join("code.txt"), &body).unwrap();
        let first = read(dir.path(), &grants(), "code.txt").unwrap();
        assert_eq!(
            (first["content"].as_str().unwrap().len(), first["truncated"].clone()),
            (MAX_READ_BYTES, json!(true))
        );
        assert!(first.get("next_offset").is_none(), "a read that asked for no range says nothing new");
        let mut got = String::new();
        let mut offset = 0u64;
        loop {
            let reply =
                read_range(dir.path(), &grants(), "code.txt", ReadRange { offset: Some(offset), ..Default::default() })
                    .unwrap();
            got.push_str(reply["content"].as_str().unwrap());
            assert_eq!(reply["offset"], json!(offset));
            match reply.get("next_offset") {
                Some(next) => offset = next.as_u64().unwrap(),
                None => {
                    assert_eq!(reply["truncated"], json!(false));
                    break;
                }
            }
        }
        assert_eq!(got, body, "the pieces together are the file");
        let end =
            read_range(dir.path(), &grants(), "code.txt", ReadRange { offset: Some(150_000), ..Default::default() })
                .unwrap();
        assert_eq!(end["content"], "");
        let past =
            read_range(dir.path(), &grants(), "code.txt", ReadRange { offset: Some(150_001), ..Default::default() });
        assert!(message(past).contains("cannot be read from byte"));
    }

    #[test]
    fn a_range_of_lines_comes_with_where_it_ends_and_where_to_go_on() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("code.txt"), numbered(1000)).unwrap();
        let reply = lines(dir.path(), 10, Some(3));
        assert_eq!(reply["content"], "line 10\nline 11\nline 12\n");
        assert_eq!((reply["start_line"].clone(), reply["end_line"].clone()), (json!(10), json!(12)));
        assert_eq!(
            (reply["total_lines"].clone(), reply["truncated"].clone(), reply["next_line"].clone()),
            (json!(1000), json!(true), json!(13))
        );
        let rest = lines(dir.path(), 998, None);
        assert_eq!(rest["content"], "line 998\nline 999\nline 1000\n");
        assert_eq!((rest["truncated"].clone(), rest.get("next_line")), (json!(false), None));
        assert_eq!(lines(dir.path(), 1, None)["end_line"], json!(DEFAULT_READ_LINES), "400 lines when it is not said");
        let beyond = lines(dir.path(), 5000, Some(10));
        assert_eq!(
            (beyond["content"].clone(), beyond["end_line"].clone(), beyond["total_lines"].clone()),
            (json!(""), Value::Null, json!(1000))
        );
    }

    #[test]
    fn lines_are_cut_at_the_size_of_a_reply_and_one_endless_line_is_cut_without_losing_count() {
        let dir = tempfile::tempdir().unwrap();
        let wide = format!("{}\n", "w".repeat(999));
        fs::write(dir.path().join("code.txt"), wide.repeat(2000)).unwrap();
        let reply = lines(dir.path(), 1, Some(MAX_READ_LINES));
        assert!(reply["content"].as_str().unwrap().len() <= MAX_READ_BYTES);
        assert_eq!(reply["truncated"], json!(true));
        let next = reply["next_line"].as_u64().unwrap();
        assert!(next > 60 && next < 70, "the reply held about 64 lines of 1000 bytes: {next}");
        assert_eq!(lines(dir.path(), next, Some(1))["start_line"], json!(next));
        // One line of 200 KiB, then two short ones.
        let endless = format!("{}\nsecond\nthird\n", "e".repeat(200_000));
        fs::write(dir.path().join("code.txt"), endless).unwrap();
        let first = lines(dir.path(), 1, Some(1));
        assert!(first["content"].as_str().unwrap().contains(" […]"), "{first}");
        assert!(first["content"].as_str().unwrap().len() <= MAX_READ_BYTES + 16);
        let second = lines(dir.path(), 2, Some(1));
        assert_eq!(
            (second["content"].clone(), second["total_lines"].clone()),
            (json!("second\n"), json!(3)),
            "the long line was one line"
        );
    }

    #[test]
    fn a_read_asks_for_a_range_in_one_way_and_nothing_odd() {
        let range = |args: Value| ReadRange::from_arguments(&args);
        assert_eq!(range(json!({"path": "a"})).unwrap(), ReadRange::default());
        assert_eq!(range(json!({"offset": 5})).unwrap().offset, Some(5));
        assert_eq!(
            range(json!({"start_line": 3, "lines": 7})).unwrap(),
            ReadRange { start_line: Some(3), lines: Some(7), offset: None }
        );
        for bad in [
            json!({"offset": 1, "start_line": 1}),
            json!({"offset": 1, "lines": 2}),
            json!({"start_line": 0}),
            json!({"start_line": 1, "lines": 0}),
            json!({"start_line": 1, "lines": MAX_READ_LINES + 1}),
            json!({"lines": 5}),
            json!({"offset": -1}),
            json!({"offset": "1"}),
            json!({"offset": 1.5}),
            json!({"offset": MAX_READ_START + 1}),
        ] {
            assert!(range(bad.clone()).is_err(), "{bad}");
        }
    }

    #[tokio::test]
    async fn the_read_tool_takes_a_range_through_the_trait_and_still_needs_the_grant() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("code.txt"), numbered(50)).unwrap();
        let mut ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("c".into()),
            grants: grants(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(dir.path().to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        };
        let reply =
            ReadTool::new().call(&ctx, json!({"path": "code.txt", "start_line": 49, "lines": 5})).await.unwrap();
        assert_eq!(reply["content"], "line 49\nline 50\n");
        assert!(ReadTool::new().call(&ctx, json!({"path": "code.txt", "start_line": 0})).await.is_err());
        ctx.grants = Grants::none();
        assert!(
            ReadTool::new().call(&ctx, json!({"path": "code.txt", "start_line": 1})).await.is_err(),
            "no grant, no lines"
        );
        assert!(ReadTool::new().spec().annotations.read_only);
    }

    fn change<'a>(old: &'a str, new: &'a str) -> Edit<'a> {
        Edit { old, new, replace_all: false }
    }

    #[test]
    fn an_edit_replaces_the_text_that_is_in_the_file_once_and_says_where() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("lib.rs"), "fn a() {}\nfn b() { 1 }\nfn c() {}\n").unwrap();
        let reply = edit(dir.path(), &grants(), "lib.rs", change("fn b() { 1 }", "fn b() { 2 }")).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("lib.rs")).unwrap(), "fn a() {}\nfn b() { 2 }\nfn c() {}\n");
        assert_eq!((reply["replacements"].clone(), reply["line"].clone()), (json!(1), json!(2)));
        assert!(reply["context"].as_str().unwrap().contains("fn b() { 2 }"), "{reply}");
        // Line endings of the file are kept: the text is matched exactly.
        fs::write(dir.path().join("win.txt"), "one\r\ntwo\r\n").unwrap();
        edit(dir.path(), &grants(), "win.txt", change("one\r\n", "uno\r\n")).unwrap();
        assert_eq!(fs::read(dir.path().join("win.txt")).unwrap(), b"uno\r\ntwo\r\n");
        assert!(message(edit(dir.path(), &grants(), "win.txt", change("one\ntwo", "x"))).contains("is not in win.txt"));
    }

    #[test]
    fn a_text_in_the_file_more_than_once_is_not_guessed_and_every_one_can_be_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "x = 1\ny = 1\nz = 1\n").unwrap();
        let refused = message(edit(dir.path(), &grants(), "a.txt", change("= 1", "= 2")));
        assert!(refused.contains("3 times") && refused.contains("replace_all"), "{refused}");
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "x = 1\ny = 1\nz = 1\n", "nothing changed");
        let all = edit(dir.path(), &grants(), "a.txt", Edit { old: "= 1", new: "= 2", replace_all: true }).unwrap();
        assert_eq!(all["replacements"], json!(3));
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "x = 2\ny = 2\nz = 2\n");
    }

    #[test]
    fn an_edit_that_would_do_nothing_or_could_do_harm_is_refused_and_leaves_the_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello").unwrap();
        fs::write(dir.path().join("bytes.bin"), [0xff, 0xfe, 0x41]).unwrap();
        fs::write(dir.path().join("big.txt"), "a".repeat(MAX_EDIT_BYTES + 1)).unwrap();
        fs::create_dir(dir.path().join("folder")).unwrap();
        assert!(message(edit(dir.path(), &grants(), "a.txt", change("", "x"))).contains("is empty"));
        assert!(
            message(edit(dir.path(), &grants(), "a.txt", change("hello", "hello"))).contains("nothing would change")
        );
        assert!(message(edit(dir.path(), &grants(), "bytes.bin", change("A", "B"))).contains("not UTF-8"));
        assert!(message(edit(dir.path(), &grants(), "big.txt", change("a", "b"))).contains("larger than"));
        assert!(message(edit(dir.path(), &grants(), "missing.txt", change("a", "b"))).contains("no such file"));
        assert!(message(edit(dir.path(), &grants(), "folder", change("a", "b"))).contains("not a file"));
        assert!(message(edit(dir.path(), &grants(), "../a.txt", change("a", "b"))).contains(".."));
        let huge = "x".repeat(MAX_EDIT_TEXT + 1);
        assert!(message(edit(dir.path(), &grants(), "a.txt", change("hello", &huge))).contains("at most"));
        assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "hello");
        // Growing a file past the limit is refused, too.
        fs::write(dir.path().join("near.txt"), format!("x{}", "a".repeat(MAX_EDIT_BYTES - 3))).unwrap();
        assert!(
            message(edit(dir.path(), &grants(), "near.txt", change("x", &"b".repeat(100)))).contains("larger than")
        );
    }

    #[test]
    fn an_edit_needs_the_right_to_read_and_the_right_to_write_that_very_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src/a.txt"), "hello").unwrap();
        fs::write(dir.path().join("other.txt"), "hello").unwrap();
        let only_write = Grants::none().with(Permission::new(Action::Write, "workspace:*"));
        assert!(
            edit(dir.path(), &only_write, "src/a.txt", change("hello", "bye")).is_err(),
            "a file nobody may read is not edited blind"
        );
        let only_read = Grants::none().with(Permission::new(Action::Read, "workspace:*"));
        assert!(edit(dir.path(), &only_read, "src/a.txt", change("hello", "bye")).is_err());
        let inside_src = Grants::none()
            .with(Permission::new(Action::Read, "workspace:src/*"))
            .with(Permission::new(Action::Write, "workspace:src/*"));
        assert!(edit(dir.path(), &inside_src, "other.txt", change("hello", "bye")).is_err());
        edit(dir.path(), &inside_src, "src/a.txt", change("hello", "bye")).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("other.txt")).unwrap(), "hello");
    }

    #[test]
    fn an_edit_never_goes_into_a_git_folder_and_never_through_a_link_that_leaves() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".git/config"), "[core]\n").unwrap();
        assert!(
            message(edit(dir.path(), &grants(), ".git/config", change("[core]", "[core]\nfsmonitor = x")))
                .contains(".git")
        );
        assert_eq!(fs::read_to_string(dir.path().join(".git/config")).unwrap(), "[core]\n");
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("secret.txt"), "top secret").unwrap();
            std::os::unix::fs::symlink(outside.path().join("secret.txt"), dir.path().join("link.txt")).unwrap();
            assert!(message(edit(dir.path(), &grants(), "link.txt", change("top", "no"))).contains("outside"));
            assert_eq!(fs::read_to_string(outside.path().join("secret.txt")).unwrap(), "top secret");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_edit_keeps_the_permissions_of_the_file_so_a_script_stays_a_script() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("run.sh");
        fs::write(&script, "#!/bin/sh\necho one\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        edit(dir.path(), &grants(), "run.sh", change("echo one", "echo two")).unwrap();
        assert_eq!(fs::metadata(&script).unwrap().permissions().mode() & 0o777, 0o755);
        write(dir.path(), &grants(), "run.sh", "#!/bin/sh\necho three\n").unwrap();
        assert_eq!(
            fs::metadata(&script).unwrap().permissions().mode() & 0o777,
            0o755,
            "a write over it keeps them too"
        );
    }

    #[tokio::test]
    async fn the_edit_tool_asks_first_takes_its_arguments_and_needs_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("x.txt"), "one two one").unwrap();
        let mut ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("c".into()),
            grants: grants(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(dir.path().to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        };
        let tool = EditTool::new();
        assert!(
            tool.spec().requires_approval && tool.spec().annotations.destructive && !tool.spec().annotations.open_world
        );
        let reply = tool
            .call(&ctx, json!({"path": "x.txt", "old_string": "one", "new_string": "1", "replace_all": true}))
            .await
            .unwrap();
        assert_eq!(reply["replacements"], json!(2));
        assert_eq!(fs::read_to_string(dir.path().join("x.txt")).unwrap(), "1 two 1");
        ctx.workspace_root = None;
        assert!(tool.call(&ctx, json!({"path": "x.txt", "old_string": "1", "new_string": "2"})).await.is_err());
    }
}

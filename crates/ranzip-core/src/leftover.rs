//! Files a work does not hand over (ADR-0114): what running its system wrote, and data files that hold accounts, password hashes or
//! sessions. The team is told not to leave them; this is what makes it so. A person may accept one by name, never an agent.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::time::Timestamp;

/// The most files held back that a work keeps by name.
pub const MAX_HELD: usize = 200;

/// Why a file is held back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldWhy {
    /// Running the system of the work added or changed it.
    Written,
    /// It is a database.
    Database,
    /// It holds a password hash.
    PasswordHash,
    /// It holds an account with its password.
    Account,
    /// It holds sessions.
    Session,
}

impl HeldWhy {
    /// As a sentence says it of a file.
    pub fn said(self) -> &'static str {
        match self {
            Self::Written => "written by the running system",
            Self::Database => "a database",
            Self::PasswordHash => "holds a password hash",
            Self::Account => "holds an account with its password",
            Self::Session => "holds sessions",
        }
    }
}

/// A file that is not handed over unless a person accepts it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldFile {
    /// Where, from the top of the repository.
    pub path: String,
    /// Why.
    pub why: HeldWhy,
    /// The content it was found with, as git names it: an acceptance is of this content and no other.
    pub object: String,
    /// The person who accepted it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_by: Option<String>,
    /// When it was accepted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_at: Option<Timestamp>,
}

const PASSWORD_KEYS: [&str; 7] =
    ["password", "passwd", "pwd", "senha", "password_hash", "passwordhash", "hashed_password"];
const NAME_KEYS: [&str; 5] = ["username", "user", "login", "usuario", "user_name"];
/// What a translation or a form calls a field: a value like these is a label, not a secret or a person.
const LABELS: [&str; 9] = ["password", "passwd", "senha", "contraseña", "密码", "username", "user", "login", "usuario"];

/// Whether a value could be a secret or somebody's name, and is not the label of a field or a description of one.
fn is_value(text: &str) -> bool {
    !text.is_empty()
        && !text.contains(char::is_whitespace)
        && !LABELS.contains(&text.to_lowercase().as_str())
        && !["string", "text", "email", "secret", "***", "********", "changeme"].contains(&text.to_lowercase().as_str())
}

fn is_email(text: &str) -> bool {
    text.split_once('@').is_some_and(|(name, host)| !name.is_empty() && host.contains('.') && !text.contains(' '))
}

/// Whether the text holds a password hash of one of the usual forms.
fn has_password_hash(text: &str) -> bool {
    let bcrypt = |at: &str| {
        let rest = at.as_bytes();
        rest.len() >= 56
            && rest[0].is_ascii_digit()
            && rest[1].is_ascii_digit()
            && rest[2] == b'$'
            && rest[3..56].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'.' || *b == b'/')
    };
    ["$2a$", "$2b$", "$2y$"].iter().any(|mark| text.match_indices(mark).any(|(at, _)| bcrypt(&text[at + 4..])))
        || ["$argon2id$v=", "$argon2i$v=", "$argon2d$v=", "pbkdf2_sha256$", "pbkdf2:sha256:", "$scrypt$"]
            .iter()
            .any(|mark| text.contains(mark))
}

fn in_json(value: &Value, depth: usize) -> Option<HeldWhy> {
    if depth > 32 {
        return None;
    }
    match value {
        Value::Array(items) => items.iter().find_map(|v| in_json(v, depth + 1)),
        Value::Object(fields) => {
            let lower: Vec<(String, &Value)> = fields.iter().map(|(k, v)| (k.to_lowercase(), v)).collect();
            let password =
                lower.iter().any(|(k, v)| PASSWORD_KEYS.contains(&k.as_str()) && v.as_str().is_some_and(is_value));
            let who = lower.iter().any(|(k, v)| {
                v.as_str().is_some_and(|v| is_email(v) || (NAME_KEYS.contains(&k.as_str()) && is_value(v)))
            });
            if password && who {
                return Some(HeldWhy::Account);
            }
            let session = lower.iter().any(|(k, v)| match k.as_str() {
                "sessions" => {
                    v.as_array().is_some_and(|a| !a.is_empty()) || v.as_object().is_some_and(|o| !o.is_empty())
                }
                "session_token" | "sessiontoken" | "session_id" | "sessionid" => {
                    v.as_str().is_some_and(|v| v.len() >= 16 && is_value(v))
                }
                _ => false,
            });
            if session {
                return Some(HeldWhy::Session);
            }
            fields.values().find_map(|v| in_json(v, depth + 1))
        }
        _ => None,
    }
}

/// A table of text: a column of passwords beside one that says whose, and at least one row.
fn in_table(text: &str, separator: char) -> Option<HeldWhy> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<String> =
        lines.next()?.split(separator).map(|c| c.trim().trim_matches('"').to_lowercase()).collect();
    let has = |names: &[&str]| header.iter().any(|c| names.contains(&c.as_str()));
    let whose = has(&NAME_KEYS) || has(&["email", "e-mail", "mail"]);
    (has(&PASSWORD_KEYS) && whose && lines.next().is_some()).then_some(HeldWhy::Account)
}

fn in_sql(text: &str) -> Option<HeldWhy> {
    let lower = text.to_lowercase();
    for statement in lower.split(';').filter(|s| s.contains("insert into")) {
        if PASSWORD_KEYS.iter().any(|k| *k != "pwd" && statement.contains(k)) && statement.contains('@') {
            return Some(HeldWhy::Account);
        }
        if statement.split("insert into").nth(1).is_some_and(|s| s.trim_start().starts_with("sessions")) {
            return Some(HeldWhy::Session);
        }
    }
    None
}

fn in_yaml(text: &str) -> Option<HeldWhy> {
    let (mut password, mut who) = (false, false);
    for line in text.lines() {
        let Some((key, value)) = line.trim_start().trim_start_matches("- ").split_once(':') else { continue };
        let (key, value) = (key.trim().to_lowercase(), value.trim().trim_matches(['"', '\'']));
        password |= PASSWORD_KEYS.contains(&key.as_str()) && is_value(value) && !value.starts_with(['{', '$', '<']);
        who |= is_email(value);
    }
    (password && who).then_some(HeldWhy::Account)
}

/// What a file holds that is not handed over without a person's word, by its path and content. Only databases and data files are
/// looked into: code is for the person's reading.
pub fn holds_accounts(path: &str, content: &str) -> Option<HeldWhy> {
    if content.starts_with("SQLite format 3\0") {
        return Some(HeldWhy::Database);
    }
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let extension = name.rsplit_once('.').map(|(_, e)| e)?;
    if !matches!(extension, "json" | "jsonl" | "ndjson" | "csv" | "tsv" | "yaml" | "yml" | "sql") {
        return None;
    }
    if has_password_hash(content) {
        return Some(HeldWhy::PasswordHash);
    }
    match extension {
        "json" => serde_json::from_str(content).ok().and_then(|v| in_json(&v, 0)),
        "jsonl" | "ndjson" => content.lines().find_map(|l| serde_json::from_str(l).ok().and_then(|v| in_json(&v, 0))),
        "csv" => in_table(content, ',').or_else(|| in_table(content, ';')),
        "tsv" => in_table(content, '\t'),
        "sql" => in_sql(content),
        _ => in_yaml(content),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accounts_hashes_sessions_and_databases_are_found() {
        let hash = format!("$2b$10${}", "a".repeat(53));
        let cases: [(&str, &str, HeldWhy); 9] = [
            ("data/users.json", r#"[{"email":"ana@example.com","password":"Test-1234"}]"#, HeldWhy::Account),
            ("data/users.json", r#"{"users":[{"username":"admin","senha":"admin123"}]}"#, HeldWhy::Account),
            ("db.json", &format!(r#"{{"u":[{{"id":1,"h":"{hash}"}}]}}"#), HeldWhy::PasswordHash),
            ("data/s.json", r#"{"sessions":{"abc":{"user":1}}}"#, HeldWhy::Session),
            ("seed.sql", "INSERT INTO users (email, password) VALUES ('a@b.com','x1');", HeldWhy::Account),
            ("users.csv", "email,password\na@b.com,Secret-9\n", HeldWhy::Account),
            ("fixtures.yml", "- email: a@b.com\n  password: Secret-9\n", HeldWhy::Account),
            ("store.db", "SQLite format 3\0rest", HeldWhy::Database),
            ("data/nameless", "SQLite format 3\0rest", HeldWhy::Database),
        ];
        for (path, content, why) in cases {
            assert_eq!(holds_accounts(path, content), Some(why), "{path}: {content}");
        }
    }

    #[test]
    fn translations_schemas_settings_and_code_are_not_taken_for_accounts() {
        for (path, content) in [
            ("i18n/en.json", r#"{"email":"Email","password":"Password","username":"Username"}"#),
            ("i18n/pt.json", r#"{"email":"E-mail","password":"Senha","login":"Entrar na conta"}"#),
            ("openapi.json", r#"{"properties":{"email":{"type":"string"},"password":{"type":"string"}}}"#),
            ("openapi.yaml", "email:\n  type: string\npassword:\n  type: string\n"),
            ("ci.yml", "env:\n  DB_PASSWORD: ${{ secrets.DB }}\n"),
            ("schema.sql", "CREATE TABLE users (email TEXT, password TEXT);\nCREATE TABLE sessions (id TEXT);"),
            ("rooms.csv", "name,size\nBlue,8\n"),
            ("template.csv", "email,password\n"),
            ("src/login.js", "const user = { email: 'a@b.com', password: 'x' };"),
            ("data/rooms.json", r#"[{"name":"Blue","size":8}]"#),
        ] {
            assert_eq!(holds_accounts(path, content), None, "{path}: {content}");
        }
    }
}

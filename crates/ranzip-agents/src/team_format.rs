//! A team as one file, `ranzip: team/1`: the same shape as an agent file, with nothing after the definition (ADR-0060).

use ranzip_core::{AgentSlug, Avatar, Picture, Team, TenantId, Timestamp};

use crate::format::{MAX_AGENT_FILE, avatar_lines, object, quote, read_avatar, split, take_picture, text, too_large};
use crate::yaml;

/// The format this build writes and reads.
pub const TEAM_FORMAT: &str = "team/1";

const KEYS: &[&str] = &["ranzip", "slug", "name", "description", "avatar", "lead", "members", "version"];

/// The file of a team.
pub fn render(team: &Team) -> String {
    let mut out = format!("---\nranzip: {TEAM_FORMAT}\n");
    out.push_str(&format!("slug: {}\n", team.slug));
    out.push_str(&format!("name: {}\n", quote(&team.name)));
    out.push_str(&format!("description: {}\n", quote(&team.description)));
    out.push_str(&avatar_lines(&team.avatar));
    out.push_str(&format!("lead: {}\n", team.lead));
    if team.members.is_empty() {
        out.push_str("members: []\n");
    } else {
        out.push_str("members:\n");
        for member in &team.members {
            out.push_str(&format!("  - {member}\n"));
        }
    }
    out.push_str(&format!("version: {}\n---\n", team.version));
    out
}

/// Read a team file. The tenant, time and version are the caller's to set.
pub fn parse(file: &str) -> Result<Team, String> {
    parse_with_picture(file).map(|(team, _)| team)
}

/// [`parse`], with the picture the file carries.
pub fn parse_with_picture(file: &str) -> Result<(Team, Option<Picture>), String> {
    if file.len() > MAX_AGENT_FILE {
        return Err(too_large());
    }
    let (front, body) = split(file)?;
    if !body.trim().is_empty() {
        return Err("A team file has nothing after its definition.".into());
    }
    let (front, picture) = take_picture(&front)?;
    let value = yaml::parse(&front)?;
    let top = object(&value, "The definition")?;
    if let Some(unknown) = top.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("The definition has a setting this version does not know: {unknown}."));
    }
    match top.get("ranzip").and_then(|v| v.as_str()) {
        Some(TEAM_FORMAT) => {}
        _ => return Err(format!("This is not a team file: it needs `ranzip: {TEAM_FORMAT}`.")),
    }
    let required = |key: &str| top.get(key).ok_or_else(|| format!("The definition needs `{key}`."));
    let slug = |value: &str| AgentSlug::new(value);
    let avatar = match top.get("avatar").filter(|v| !v.is_null()) {
        Some(v) => read_avatar(v)?,
        None => Avatar::default(),
    };
    let members = match top.get("members") {
        None | Some(serde_json::Value::Null) => Vec::new(),
        Some(serde_json::Value::Array(list)) => {
            list.iter().map(|m| slug(&text(m, "a member")?)).collect::<Result<_, _>>()?
        }
        Some(_) => return Err("members is a list of agent names.".into()),
    };
    let team = Team {
        tenant: TenantId::local(),
        slug: slug(&text(required("slug")?, "slug")?)?,
        name: text(required("name")?, "name")?,
        description: top.get("description").map(|v| text(v, "description")).transpose()?.unwrap_or_default(),
        avatar,
        lead: slug(&text(required("lead")?, "lead")?)?,
        members,
        updated_at: Timestamp(0),
        version: 1,
    };
    Ok((team, picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_file_round_trips_and_invented_settings_are_refused() {
        let team = Team {
            tenant: TenantId::local(),
            slug: AgentSlug::new("desk").unwrap(),
            name: "Research \"desk\"".into(),
            description: "Finds things.\nTwice.".into(),
            avatar: Avatar::default(),
            lead: AgentSlug::new("lead").unwrap(),
            members: vec![AgentSlug::new("researcher").unwrap()],
            updated_at: Timestamp(0),
            version: 3,
        };
        let read = parse(&render(&team)).unwrap();
        assert!(read.same_content(&team), "{read:?}");
        assert_eq!(read.slug, team.slug);
        assert!(
            parse(&render(&team).replace("lead: lead", "lead: lead\naccess: [\"write:*\"]"))
                .unwrap_err()
                .contains("access")
        );
        assert!(parse("---\nranzip: agent/1\nslug: a\n---\n").unwrap_err().contains("not a team file"));
        assert!(parse(&format!("{}\nBody", render(&team))).unwrap_err().contains("nothing after"));
        let mut faced = team.clone();
        let picture = Picture::read(
            b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x08\0\0\0\x08\x08\x06\0\0\0\0\0\0\0\0\0\0\x01IDAT\x07\0\0\0\0\0\0\0\0IEND\0\0\0\0".to_vec(),
        )
        .unwrap();
        faced.avatar.image = Some(picture.hash());
        let (read, carried) = parse_with_picture(&crate::format::embed_picture(&render(&faced), &picture)).unwrap();
        assert!(read.same_content(&faced) && carried == Some(picture), "{read:?}");
        assert_eq!(parse_with_picture(&render(&faced)).unwrap().1, None);
        assert!(parse(&"x".repeat(MAX_AGENT_FILE + 1)).unwrap_err().contains("too large"));
    }
}

//! Teams: a lead and the colleagues it may ask (ADR-0031). A team is a record; running one runs its lead with the members added to
//! what it may ask.

use ranzip_agents::{AgentAsk, AgentCard, ModelResolver, starters};
use std::collections::BTreeMap;

use ranzip_core::{AgentSlug, AgentStore, Avatar, Clock, NewExecution, SystemClock, Team, TeamVersion, TemplateWords};

use crate::agents::TemplateInstalled;
use crate::{Hub, HubError};

/// A team with the agents it names, as the screens show it.
#[derive(Clone, Debug)]
pub struct TeamCard {
    /// The team itself.
    pub team: Team,
    /// Its lead, when that agent exists.
    pub lead: Option<AgentCard>,
    /// The members that exist.
    pub members: Vec<AgentCard>,
    /// Names the team lists that are not agents (any more).
    pub missing: Vec<String>,
}

/// A starter team, as the gallery offers it.
#[derive(Clone, Debug)]
pub struct TeamTemplate {
    /// What to type after `--template`.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Its face.
    pub emoji: String,
    /// Its colour name.
    pub color: String,
    /// The lead's slug.
    pub lead: String,
    /// The members' slugs.
    pub members: Vec<String>,
    /// A team with this id already exists.
    pub installed: bool,
}

/// What installing a starter team did.
#[derive(Clone, Debug)]
pub struct TeamInstalled {
    /// The team.
    pub team: Team,
    /// The agents that were added (the ones that were already here are not touched).
    pub added: Vec<TemplateInstalled>,
}

use ranzip_agents::diff::{DiffLine, diff_text};
use ranzip_agents::format::embed_picture;
use ranzip_agents::team_format;

impl Hub {
    async fn team_card(&self, team: Team) -> Result<TeamCard, HubError> {
        let cards = self.agent_cards(true).await?;
        let find = |slug: &AgentSlug| cards.iter().find(|c| c.slug == slug.as_str()).cloned();
        let lead = find(&team.lead);
        let members: Vec<AgentCard> = team.members.iter().filter_map(find).collect();
        // An archived agent still has its card, so the team can show who it is, but it cannot work.
        let missing: Vec<String> = std::iter::once(&team.lead)
            .chain(team.members.iter())
            .filter(|slug| find(slug).is_none_or(|card| card.archived))
            .map(|slug| slug.to_string())
            .collect();
        Ok(TeamCard { team, lead, members, missing })
    }

    /// Every team, by slug.
    pub async fn teams(&self) -> Result<Vec<TeamCard>, HubError> {
        let mut out = Vec::new();
        for team in self.agents.teams(&self.tenant).await? {
            out.push(self.team_card(team).await?);
        }
        Ok(out)
    }

    /// One team by name.
    pub async fn team(&self, slug: &str) -> Result<TeamCard, HubError> {
        let slug = AgentSlug::new(slug).map_err(HubError::new)?;
        let team =
            self.agents.team(&self.tenant, &slug).await?.ok_or_else(|| {
                HubError::new(format!("There is no team called {slug}. `ranzip team list` shows them."))
            })?;
        self.team_card(team).await
    }

    /// Make a team, or change the one with this slug. The lead and every member must be an agent that exists.
    pub async fn save_team(&self, team: Team) -> Result<TeamCard, HubError> {
        self.save_team_noting(team, None).await
    }

    /// Make a team that is not here yet: a name that is taken is refused rather than changed. `note` says why.
    pub async fn create_team(&self, team: Team, note: &str) -> Result<TeamCard, HubError> {
        self.write_team(team, Some(note.to_string()), true).await
    }

    /// [`Hub::save_team`], keeping why this version was made.
    pub async fn save_team_noting(&self, team: Team, note: Option<String>) -> Result<TeamCard, HubError> {
        self.write_team(team, note, false).await
    }

    async fn write_team(&self, mut team: Team, note: Option<String>, new: bool) -> Result<TeamCard, HubError> {
        if new && self.agents.team(&self.tenant, &team.slug).await?.is_some() {
            return Err(HubError::new(format!("There is already a team called {}.", team.slug)));
        }
        team.tenant = self.tenant.clone();
        team.updated_at = SystemClock.now();
        team.validate()?;
        self.require_picture(&team.avatar).await?;
        let cards = self.agent_cards(false).await?;
        for name in std::iter::once(&team.lead).chain(team.members.iter()) {
            if !cards.iter().any(|c| c.slug == name.as_str()) {
                return Err(HubError::new(format!(
                    "There is no agent called {name} (or it is archived), so it cannot be in a team. `ranzip agent list` shows them."
                )));
            }
        }
        let saved = if new {
            self.agents.add_team(&self.tenant, team, note).await?
        } else {
            self.agents.put_team(&self.tenant, team, note).await?
        };
        self.team_card(saved).await
    }

    /// A team as a `team/1` file, the newest version unless one is named.
    pub async fn export_team(&self, slug: &str, version: Option<u32>) -> Result<String, HubError> {
        let team = self.team_version(slug, version).await?;
        let file = team_format::render(&team);
        match &team.avatar.image {
            Some(hash) => Ok(match self.picture(hash).await? {
                Some(picture) => embed_picture(&file, &picture),
                None => file,
            }),
            None => Ok(file),
        }
    }

    /// One version of a team.
    pub async fn team_version(&self, slug: &str, version: Option<u32>) -> Result<Team, HubError> {
        let current = self.team(slug).await?.team;
        let Some(wanted) = version else { return Ok(current) };
        self.team_history(slug).await?.into_iter().find(|v| v.team.version == wanted).map(|v| v.team).ok_or_else(|| {
            HubError::new(format!("{slug} has no version {wanted}. `ranzip team versions {slug}` lists them."))
        })
    }

    /// Every version of a team, newest first.
    pub async fn team_history(&self, slug: &str) -> Result<Vec<TeamVersion>, HubError> {
        let current = self.team(slug).await?.team;
        Ok(self.agents.team_versions(&self.tenant, &current.slug).await?)
    }

    /// What changed between two versions of a team, over their files.
    pub async fn diff_team(&self, slug: &str, from: u32, to: u32) -> Result<Vec<DiffLine>, HubError> {
        let a = self.team_version(slug, Some(from)).await?;
        let b = self.team_version(slug, Some(to)).await?;
        Ok(diff_text(&team_format::render(&a), &team_format::render(&b)))
    }

    /// Go back to an older version by saving its content again, as a new version.
    pub async fn rollback_team(&self, slug: &str, to: u32) -> Result<TeamCard, HubError> {
        let old = self.team_version(slug, Some(to)).await?;
        self.save_team_noting(old, Some(format!("Back to version {to}."))).await
    }

    /// Import a team file. Over a team that is already here, a file that lets the lead ask more agents, or hands the work to
    /// another lead, is refused until the person accepts it.
    pub async fn import_team(
        &self,
        file: &str,
        rename: Option<&str>,
        note: Option<String>,
        accept_wider: bool,
    ) -> Result<TeamCard, HubError> {
        let (mut team, picture) = team_format::parse_with_picture(file).map_err(HubError::new)?;
        if let Some(rename) = rename {
            team.slug = AgentSlug::new(rename).map_err(HubError::new)?;
        }
        team.tenant = self.tenant.clone();
        if !accept_wider && let Some(current) = self.agents.team(&self.tenant, &team.slug).await? {
            let mut wider = Vec::new();
            if team.lead != current.lead {
                wider.push(format!("lead {}", team.lead));
            }
            let had: Vec<&AgentSlug> = std::iter::once(&current.lead).chain(current.members.iter()).collect();
            wider.extend(team.members.iter().filter(|m| !had.contains(m)).map(|m| format!("member {m}")));
            if !wider.is_empty() {
                return Err(HubError::coded(
                    "team.widens_access",
                    [("slug", team.slug.to_string()), ("items", wider.join(", "))],
                ));
            }
        }
        if let Some(picture) = picture {
            self.agents.put_picture(&self.tenant, picture, SystemClock.now()).await?;
        }
        self.save_team_noting(team, note).await
    }

    /// Delete a team. The agents in it stay.
    pub async fn remove_team(&self, slug: &str) -> Result<(), HubError> {
        let parsed = AgentSlug::new(slug).map_err(HubError::new)?;
        if self.agents.remove_team(&self.tenant, &parsed).await? {
            Ok(())
        } else {
            Err(HubError::new(format!("There is no team called {slug}.")))
        }
    }

    /// The execution for a request to a team: its lead runs, and may ask the members.
    pub async fn prepare_team_run(
        &self,
        slug: &str,
        mut ask: AgentAsk,
        resolver: &dyn ModelResolver,
    ) -> Result<NewExecution, HubError> {
        let card = self.team(slug).await?;
        if let Some(gone) = card.missing.first() {
            return Err(HubError::new(format!(
                "The team {slug} lists {gone}, which is archived or not an agent any more. Change the team (or bring that agent back)."
            )));
        }
        ask.team = Some(card.team.slug.to_string());
        ask.team_version = Some(card.team.version);
        ask.extra_access.extend(card.team.access());
        self.prepare_agent_run(card.team.lead.as_str(), None, ask, resolver).await
    }

    /// The ready-made teams, with whether each is already here.
    pub async fn team_templates(&self) -> Result<Vec<TeamTemplate>, HubError> {
        let mut out = Vec::new();
        for t in starters::teams() {
            let slug = AgentSlug::new(t.id).map_err(HubError::new)?;
            out.push(TeamTemplate {
                id: t.id.into(),
                name: t.name.into(),
                description: t.description.into(),
                emoji: t.emoji.into(),
                color: t.color.into(),
                lead: t.lead.into(),
                members: t.members.iter().map(|m| m.to_string()).collect(),
                installed: self.agents.team(&self.tenant, &slug).await?.is_some(),
            });
        }
        Ok(out)
    }

    /// Install a starter team: the agents it names that are not here yet (with their skills and cases), then the team itself. An
    /// agent that already exists is left as it is, so nothing a person changed is overwritten.
    pub async fn add_team_template(&self, id: &str) -> Result<TeamInstalled, HubError> {
        self.add_team_template_as(id, &TemplateWords::default(), &BTreeMap::new()).await
    }

    /// [`add_team_template`](Self::add_team_template), calling the team, and each agent it adds (by its template's id), what the
    /// person's language calls them.
    pub async fn add_team_template_as(
        &self,
        id: &str,
        words: &TemplateWords,
        agents: &BTreeMap<String, TemplateWords>,
    ) -> Result<TeamInstalled, HubError> {
        let template = starters::team(id).ok_or_else(|| {
            let known: Vec<&str> = starters::teams().iter().map(|t| t.id).collect();
            HubError::new(format!(
                "There is no team template called {id}. The team templates are: {}.",
                known.join(", ")
            ))
        })?;
        let mut added = Vec::new();
        for agent in std::iter::once(&template.lead).chain(template.members.iter()) {
            let slug = AgentSlug::new(*agent).map_err(HubError::new)?;
            if self.agents.agent_by_slug(&self.tenant, &slug).await?.is_none() {
                let called = agents.get(*agent).cloned().unwrap_or_default();
                added.push(self.add_template_as(agent, None, &called).await?);
            }
        }
        let (mut name, mut description) = (template.name.to_string(), template.description.to_string());
        words.apply(&mut name, &mut description);
        let team = Team {
            tenant: self.tenant.clone(),
            slug: AgentSlug::new(template.id).map_err(HubError::new)?,
            name,
            description,
            avatar: Avatar { emoji: template.emoji.into(), color: template.color.into(), image: None },
            lead: AgentSlug::new(template.lead).map_err(HubError::new)?,
            members: template
                .members
                .iter()
                .map(|m| AgentSlug::new(*m).map_err(HubError::new))
                .collect::<Result<_, _>>()?,
            updated_at: SystemClock.now(),
            version: 1,
        };
        let saved = self.save_team_noting(team, Some(format!("From the {id} template."))).await?;
        Ok(TeamInstalled { team: saved.team, added })
    }
}

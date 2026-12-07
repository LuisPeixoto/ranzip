//! What is remembered as a graph (ADR-0085): who holds each memory, what it is about, where it was learned, what it replaced
//! and which memories are about each other. The command line and the app draw the same graph, so it is built here.

use std::collections::{BTreeMap, HashMap, HashSet};

use ranzip_core::{
    AgentId, AgentStore, ExecutionId, ExecutionRepository, MemoryChange, MemoryFilter, MemoryId, MemoryItem,
    MemoryOrigin, MemoryStatus, MemoryStore, Scope, TenantId, Timestamp, redact_text,
};
use serde::{Deserialize, Serialize};

use crate::text::cut;

/// Above this many memories they are gathered by subject.
pub const MAX_MEMORY_NODES: usize = 1_500;
/// Most memories read for a graph.
pub const MAX_ITEMS: usize = 10_000;
/// Two memories closer in meaning than this are joined.
pub const SIMILAR_AT: f32 = 0.80;
/// Most of those joins one memory takes part in.
pub const SIMILAR_PER_NODE: usize = 3;
/// Most memories compared with each other by meaning, the newest first.
pub const MAX_COMPARED: usize = 1_000;
/// Characters of the name of a conversation.
pub const MAX_LABEL: usize = 60;
/// Conversations of an agent whose names are read.
const NAMED_CONVERSATIONS: usize = 500;

const DAY_MS: i64 = 86_400_000;
const WEEK_MS: i64 = 7 * DAY_MS;

/// What a node stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// An agent, which holds memories of its own.
    Agent,
    /// Everything, a project or a conversation that memories apply to.
    Scope,
    /// What several memories are about; with a count when they are gathered in it.
    Subject,
    /// One memory.
    Memory,
    /// A conversation, or a run, something was learned in.
    Conversation,
}

/// How two nodes are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// An owner holds a subject or a memory.
    Holds,
    /// A memory is about a subject.
    About,
    /// A memory was learned or proposed in a conversation.
    LearnedIn,
    /// The first replaced the second, or will once approved.
    Replaced,
    /// Said to be about each other.
    Related,
    /// Close in meaning.
    Similar,
}

/// What is shown of one memory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoryNode {
    /// `fact`, `preference` or `learning`.
    pub kind: String,
    /// `active`, `waiting`, `replaced` or `expired`.
    pub status: String,
    /// An agent learned it.
    pub learned: bool,
    /// A person wrote it or looked at it.
    pub reviewed: bool,
    /// The words of the person it comes from.
    pub quote: Option<String>,
    /// What it is about.
    pub subject: Option<String>,
    /// How many times it went into a run.
    pub uses: u32,
}

/// One node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    /// Unique in the graph: `a:` agent, `g`, `p:`, `c:` scope, `s:` subject, `m:` memory, `t:` conversation, `r:` run.
    pub id: String,
    /// What it is.
    pub kind: NodeKind,
    /// What it is called; the words of a memory.
    pub label: String,
    /// When it first existed.
    pub at: i64,
    /// The owner it belongs to; empty for an owner or a conversation.
    pub owner: String,
    /// For a memory.
    pub memory: Option<MemoryNode>,
    /// The run to open: where a memory was learned, or the newest of a conversation.
    pub run: Option<ExecutionId>,
    /// How many memories are gathered in it; 0 when none are.
    pub count: u32,
}

/// One join.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edge {
    /// A node id.
    pub from: String,
    /// A node id.
    pub to: String,
    /// How.
    pub kind: EdgeKind,
}

/// What learning did in one week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Week {
    /// Monday, 00:00 UTC.
    pub start: i64,
    /// Added, or approved by a person.
    pub learned: u32,
    /// Confirmed again.
    pub reinforced: u32,
    /// Corrected.
    pub corrected: u32,
}

/// The whole graph.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    /// Owners first, then subjects, memories and conversations.
    pub nodes: Vec<Node>,
    /// The joins between them.
    pub edges: Vec<Edge>,
    /// Weeks in which learning did something, oldest first.
    pub weeks: Vec<Week>,
    /// How many memories it covers.
    pub memories: u32,
    /// There were too many to draw one by one, so they are gathered by subject.
    pub grouped: bool,
}

/// Where a memory was learned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// The conversation of the run, when it has one.
    pub conversation: Option<String>,
    /// What the conversation, or the run, is called.
    pub label: String,
}

/// What a graph is built from.
#[derive(Debug, Default)]
pub struct Input {
    /// The memories, replaced ones included.
    pub items: Vec<MemoryItem>,
    /// Pairs said to be about each other.
    pub links: Vec<(MemoryId, MemoryId)>,
    /// What learning did.
    pub changes: Vec<MemoryChange>,
    /// The runs memories came from; a deleted run is not here.
    pub runs: HashMap<ExecutionId, Origin>,
    /// What each agent is called.
    pub agents: HashMap<AgentId, String>,
    /// Vectors of memories, when an embeddings model is chosen.
    pub vectors: Vec<(MemoryId, Vec<f32>)>,
}

fn node(id: String, kind: NodeKind, label: String, at: i64) -> Node {
    Node { id, kind, label, at, owner: String::new(), memory: None, run: None, count: 0 }
}

fn owner_of(scope: &Scope, agents: &HashMap<AgentId, String>) -> (String, NodeKind, String) {
    match scope {
        Scope::Global => ("g".into(), NodeKind::Scope, "global".into()),
        Scope::Project(path) => {
            let name = path.rsplit(['/', '\\']).find(|p| !p.is_empty()).unwrap_or(path);
            (format!("p:{path}"), NodeKind::Scope, name.to_string())
        }
        Scope::Conversation(id) => (format!("c:{id}"), NodeKind::Scope, cut(id.as_str(), MAX_LABEL)),
        Scope::Agent(id) => {
            let name = agents.get(id).cloned().unwrap_or_else(|| id.to_string());
            (format!("a:{id}"), NodeKind::Agent, name)
        }
    }
}

fn memory_id(id: MemoryId) -> String {
    format!("m:{id}")
}

fn status(item: &MemoryItem, now: Timestamp) -> &'static str {
    match item.status {
        MemoryStatus::Waiting => "waiting",
        MemoryStatus::Superseded => "replaced",
        MemoryStatus::Active if !item.in_force(now) => "expired",
        MemoryStatus::Active => "active",
    }
}

fn came_from(origin: &MemoryOrigin) -> Option<ExecutionId> {
    match origin {
        MemoryOrigin::User { .. } => None,
        MemoryOrigin::Model { execution_id, .. } | MemoryOrigin::Learned { execution_id, .. } => Some(*execution_id),
    }
}

/// The Monday, 00:00 UTC, of the week `at` is in. The first day of 1970 was a Thursday.
pub fn week_of(at: i64) -> i64 {
    (at + 3 * DAY_MS).div_euclid(WEEK_MS) * WEEK_MS - 3 * DAY_MS
}

fn weeks(changes: &[MemoryChange], shown: &HashSet<MemoryId>) -> Vec<Week> {
    let mut found: BTreeMap<i64, Week> = BTreeMap::new();
    for change in changes.iter().filter(|c| shown.contains(&c.item)) {
        let start = week_of(change.at.millis());
        let week = found.entry(start).or_insert(Week { start, ..Week::default() });
        match change.kind.as_str() {
            "added" | "approved" => week.learned += 1,
            "reinforced" => week.reinforced += 1,
            "corrected" => week.corrected += 1,
            _ => {}
        }
    }
    found.into_values().filter(|w| w.learned + w.reinforced + w.corrected > 0).collect()
}

/// Pairs of the newest memories that are close in meaning, the closest first, a few for each.
fn alike(vectors: &[(MemoryId, Vec<f32>)], taken: &HashSet<(MemoryId, MemoryId)>) -> Vec<(MemoryId, MemoryId)> {
    let mut pairs = Vec::new();
    for (i, (a, left)) in vectors.iter().enumerate() {
        for (b, right) in &vectors[i + 1..] {
            if left.len() != right.len() || taken.contains(&(*a, *b)) || taken.contains(&(*b, *a)) {
                continue;
            }
            // Stored vectors have length one, so this is the cosine.
            let score: f32 = left.iter().zip(right).map(|(x, y)| x * y).sum();
            if score >= SIMILAR_AT {
                pairs.push((score, *a, *b));
            }
        }
    }
    pairs.sort_by(|x, y| y.0.total_cmp(&x.0).then_with(|| (x.1, x.2).cmp(&(y.1, y.2))));
    let mut degree: HashMap<MemoryId, usize> = HashMap::new();
    let mut out = Vec::new();
    for (_, a, b) in pairs {
        let full = |id| degree.get(&id).is_some_and(|n| *n >= SIMILAR_PER_NODE);
        if full(a) || full(b) {
            continue;
        }
        *degree.entry(a).or_default() += 1;
        *degree.entry(b).or_default() += 1;
        out.push((a, b));
    }
    out
}

/// Build the graph of these memories.
pub fn build(mut input: Input, now: Timestamp) -> Graph {
    input.items.sort_by(|a, b| a.created_at.millis().cmp(&b.created_at.millis()).then(a.id.cmp(&b.id)));
    let shown: HashSet<MemoryId> = input.items.iter().map(|i| i.id).collect();
    let grouped = input.items.len() > MAX_MEMORY_NODES;
    let mut owners: BTreeMap<String, Node> = BTreeMap::new();
    let mut subjects: BTreeMap<String, Node> = BTreeMap::new();
    let mut memories = Vec::new();
    let mut conversations: BTreeMap<String, Node> = BTreeMap::new();
    let mut edges = Vec::new();
    let edge = |from: &str, to: &str, kind| Edge { from: from.into(), to: to.into(), kind };

    for item in &input.items {
        let at = item.created_at.millis();
        let (owner, kind, name) = owner_of(&item.scope, &input.agents);
        owners.entry(owner.clone()).or_insert_with(|| node(owner.clone(), kind, name, at));
        let subject = item.subject.as_deref().map(str::trim).filter(|s| !s.is_empty());
        // Without a subject, a gathered memory goes with the others of its kind.
        let held = subject.map(|s| (format!("s:{owner}:{}", s.to_lowercase()), s.to_string())).or_else(|| {
            grouped.then(|| (format!("s:{owner}::{}", item.kind.as_str()), item.kind.as_str().to_string()))
        });
        if let Some((id, label)) = &held {
            let entry = subjects.entry(id.clone()).or_insert_with(|| {
                edges.push(edge(&owner, id, EdgeKind::Holds));
                Node { owner: owner.clone(), ..node(id.clone(), NodeKind::Subject, label.clone(), at) }
            });
            entry.count += u32::from(grouped);
        }
        if grouped {
            continue;
        }
        let id = memory_id(item.id);
        match &held {
            Some((subject, _)) => edges.push(edge(&id, subject, EdgeKind::About)),
            None => edges.push(edge(&owner, &id, EdgeKind::Holds)),
        }
        let run = came_from(&item.origin);
        let origin = run.and_then(|r| input.runs.get(&r).map(|o| (r, o)));
        if let Some((run, origin)) = origin {
            let place = match &origin.conversation {
                Some(c) => format!("t:{c}"),
                None => format!("r:{run}"),
            };
            let entry = conversations
                .entry(place.clone())
                .or_insert_with(|| node(place.clone(), NodeKind::Conversation, origin.label.clone(), at));
            // Items come oldest first, so the newest run is the one left.
            entry.run = Some(run);
            edges.push(edge(&id, &place, EdgeKind::LearnedIn));
        }
        let (learned, quote) = match &item.origin {
            MemoryOrigin::Learned { quote, .. } => (true, quote.clone()),
            _ => (false, None),
        };
        memories.push(Node {
            owner: owner.clone(),
            memory: Some(MemoryNode {
                kind: item.kind.as_str().into(),
                status: status(item, now).into(),
                learned,
                reviewed: !item.origin.unreviewed(),
                quote,
                subject: subject.map(str::to_string),
                uses: item.use_count,
            }),
            run: origin.map(|(run, _)| run),
            ..node(id, NodeKind::Memory, item.content.clone(), at)
        });
    }

    if !grouped {
        let mut joined = HashSet::new();
        for item in &input.items {
            if let Some(newer) = item.superseded_by.filter(|n| shown.contains(n)) {
                edges.push(edge(&memory_id(newer), &memory_id(item.id), EdgeKind::Replaced));
                joined.insert((newer, item.id));
            }
            if item.status == MemoryStatus::Waiting
                && let MemoryOrigin::Learned { replaces, .. } = &item.origin
            {
                for old in replaces.iter().filter(|o| shown.contains(o)) {
                    edges.push(edge(&memory_id(item.id), &memory_id(*old), EdgeKind::Replaced));
                    joined.insert((item.id, *old));
                }
            }
        }
        for (a, b) in &input.links {
            if shown.contains(a) && shown.contains(b) && !joined.contains(&(*b, *a)) && joined.insert((*a, *b)) {
                edges.push(edge(&memory_id(*a), &memory_id(*b), EdgeKind::Related));
            }
        }
        // Newest first, so that the cap keeps what is recent.
        let order: HashMap<MemoryId, usize> = input.items.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
        input.vectors.retain(|(id, _)| order.contains_key(id));
        input.vectors.sort_by(|a, b| order[&b.0].cmp(&order[&a.0]));
        input.vectors.truncate(MAX_COMPARED);
        for (a, b) in alike(&input.vectors, &joined) {
            edges.push(edge(&memory_id(a), &memory_id(b), EdgeKind::Similar));
        }
    }

    let nodes = owners.into_values().chain(subjects.into_values()).chain(memories).chain(conversations.into_values());
    Graph {
        nodes: nodes.collect(),
        edges,
        weeks: weeks(&input.changes, &shown),
        memories: input.items.len() as u32,
        grouped,
    }
}

/// Read what the graph of a tenant, or of one agent, is made of and build it. `names` says what agents are called; an agent
/// it does not name goes by its short name.
pub async fn gather(
    store: &dyn MemoryStore,
    repository: &dyn ExecutionRepository,
    agents: &dyn AgentStore,
    tenant: &TenantId,
    only: Option<AgentId>,
    mut names: HashMap<AgentId, String>,
    now: Timestamp,
) -> ranzip_core::Result<Graph> {
    let filter = MemoryFilter { include_inactive: true, limit: MAX_ITEMS, ..MemoryFilter::default() };
    let mut items = store.all_memory(tenant, &filter, now).await?;
    if let Some(agent) = only {
        items.retain(|i| i.scope == Scope::Agent(agent));
    }
    for agent in agents.agents(tenant, true).await? {
        names.entry(agent.id).or_insert_with(|| agent.slug.to_string());
    }
    let mut titles: HashMap<String, String> = HashMap::new();
    let owners: HashSet<AgentId> =
        items.iter().filter_map(|i| if let Scope::Agent(id) = i.scope { Some(id) } else { None }).collect();
    for agent in owners {
        for conversation in agents.conversations(tenant, agent, NAMED_CONVERSATIONS).await? {
            titles.insert(conversation.conversation.to_string(), conversation.title);
        }
    }
    let mut runs = HashMap::new();
    if items.len() <= MAX_MEMORY_NODES {
        for id in items.iter().filter_map(|i| came_from(&i.origin)) {
            if runs.contains_key(&id) {
                continue;
            }
            let Some(run) = repository.load(id).await? else { continue };
            if run.erased || &run.tenant != tenant {
                continue;
            }
            let conversation = run.conversation.map(|c| c.to_string());
            let named = conversation.as_ref().and_then(|c| titles.get(c)).map(String::as_str);
            let words = named.unwrap_or(&run.request.prompt);
            let label = cut(&redact_text(words.lines().next().unwrap_or_default()), MAX_LABEL);
            runs.insert(id, Origin { conversation, label });
        }
    }
    let mut vectors = Vec::new();
    if items.len() <= MAX_MEMORY_NODES
        && let Some(model) = store.settings(tenant).await?.embedding_model
    {
        let newest: Vec<MemoryId> = items.iter().map(|i| i.id).collect();
        vectors = store.memory_vectors(tenant, &model, &newest).await?;
    }
    let input = Input {
        links: store.memory_links(tenant).await?,
        changes: store.memory_changes(tenant).await?,
        items,
        runs,
        agents: names,
        vectors,
    };
    Ok(build(input, now))
}

#[cfg(test)]
mod tests {
    use ranzip_core::{MemoryKind, TenantId};

    use super::*;

    const NOW: Timestamp = Timestamp(2_000_000_000_000);

    fn item(agent: AgentId, content: &str, subject: Option<&str>, at: i64) -> MemoryItem {
        MemoryItem {
            id: MemoryId::new(),
            tenant: TenantId::local(),
            scope: Scope::Agent(agent),
            kind: MemoryKind::Fact,
            subject: subject.map(str::to_string),
            content: content.into(),
            status: MemoryStatus::Active,
            superseded_by: None,
            origin: MemoryOrigin::User { name: "cli".into() },
            created_at: Timestamp(at),
            updated_at: Timestamp(at),
            confirmed_at: Timestamp(at),
            valid_until: None,
            last_used_at: None,
            use_count: 0,
        }
    }

    fn learned(run: ExecutionId, replaces: Vec<MemoryId>) -> MemoryOrigin {
        MemoryOrigin::Learned { execution_id: run, model: "m".into(), quote: None, replaces, approved_by: None }
    }

    fn joins(graph: &Graph, kind: EdgeKind) -> Vec<(String, String)> {
        graph.edges.iter().filter(|e| e.kind == kind).map(|e| (e.from.clone(), e.to.clone())).collect()
    }

    #[test]
    fn owners_hold_subjects_and_memories_and_a_conversation_is_where_they_were_learned() {
        let agent = AgentId::new();
        let (talked, alone, gone) = (ExecutionId::new(), ExecutionId::new(), ExecutionId::new());
        let mut old = item(agent, "The date is March 3.", Some("Launch"), 10);
        let mut new = item(agent, "The date is April 7.", Some("launch"), 20);
        new.origin = learned(talked, vec![old.id]);
        old.status = MemoryStatus::Superseded;
        old.superseded_by = Some(new.id);
        let mut free = item(agent, "Answer briefly.", None, 30);
        free.origin = learned(alone, vec![]);
        let mut orphan = item(agent, "From a deleted run.", None, 40);
        orphan.origin = learned(gone, vec![]);
        let mut waits = item(agent, "Answer at length.", None, 50);
        waits.status = MemoryStatus::Waiting;
        waits.origin = learned(alone, vec![free.id]);
        let (old_id, new_id, free_id, waits_id, orphan_id) =
            (memory_id(old.id), memory_id(new.id), memory_id(free.id), memory_id(waits.id), memory_id(orphan.id));
        let links = vec![(new.id, free.id), (free.id, new.id), (new.id, old.id), (new.id, MemoryId::new())];
        let input = Input {
            items: vec![waits, orphan, free, new, old],
            links,
            runs: HashMap::from([
                (talked, Origin { conversation: Some("talk".into()), label: "Dates".into() }),
                (alone, Origin { conversation: None, label: "Be brief".into() }),
            ]),
            agents: HashMap::from([(agent, "Researcher".into())]),
            ..Input::default()
        };
        let graph = build(input, NOW);
        let owner = format!("a:{agent}");
        let subject = format!("s:{owner}:launch");
        assert_eq!((graph.memories, graph.grouped), (5, false));
        assert_eq!(graph.nodes[0].label, "Researcher");
        assert_eq!(graph.nodes.iter().filter(|n| n.kind == NodeKind::Subject).count(), 1, "capitals do not make two");
        assert!(joins(&graph, EdgeKind::Holds).contains(&(owner.clone(), subject.clone())));
        assert!(joins(&graph, EdgeKind::Holds).contains(&(owner.clone(), free_id.clone())));
        assert!(joins(&graph, EdgeKind::About).contains(&(old_id.clone(), subject.clone())));
        assert_eq!(
            joins(&graph, EdgeKind::LearnedIn),
            [
                (new_id.clone(), "t:talk".into()),
                (free_id.clone(), format!("r:{alone}")),
                (waits_id.clone(), format!("r:{alone}"))
            ]
        );
        assert_eq!(
            joins(&graph, EdgeKind::Replaced),
            [(new_id.clone(), old_id.clone()), (waits_id.clone(), free_id.clone())]
        );
        assert_eq!(
            joins(&graph, EdgeKind::Related),
            [(new_id, free_id)],
            "once, and not what replaced is not also related"
        );
        let of = |id: &str| graph.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!(of(&old_id).memory.as_ref().unwrap().status, "replaced");
        assert_eq!(of(&waits_id).memory.as_ref().unwrap().status, "waiting");
        assert!(of(&orphan_id).run.is_none(), "a deleted run is not offered to open");
        assert_eq!(of(&format!("r:{alone}")).run, Some(alone));
    }

    #[test]
    fn too_many_memories_are_gathered_by_subject_and_counted() {
        let agent = AgentId::new();
        let mut items: Vec<MemoryItem> =
            (0..MAX_MEMORY_NODES as i64).map(|n| item(agent, "A thing.", Some("things"), n)).collect();
        items.push(item(agent, "Alone.", None, 1));
        let graph = build(Input { items, ..Input::default() }, NOW);
        assert!(graph.grouped);
        assert_eq!(graph.memories as usize, MAX_MEMORY_NODES + 1);
        assert!(graph.nodes.iter().all(|n| n.kind != NodeKind::Memory));
        let counts: Vec<(String, u32)> =
            graph.nodes.iter().filter(|n| n.kind == NodeKind::Subject).map(|n| (n.label.clone(), n.count)).collect();
        assert_eq!(counts, [("fact".to_string(), 1), ("things".to_string(), MAX_MEMORY_NODES as u32)]);
        assert_eq!(graph.edges.len(), 2);
    }

    #[test]
    fn memories_close_in_meaning_are_joined_a_few_each() {
        let agent = AgentId::new();
        let items: Vec<MemoryItem> = (0..6).map(|n| item(agent, "Same.", None, n)).collect();
        let mut vectors: Vec<(MemoryId, Vec<f32>)> = items.iter().map(|i| (i.id, vec![1.0, 0.0])).collect();
        vectors[5].1 = vec![0.0, 1.0];
        let far = memory_id(items[5].id);
        let related = (items[0].id, items[1].id);
        let graph = build(Input { items, vectors, links: vec![related], ..Input::default() }, NOW);
        let similar = joins(&graph, EdgeKind::Similar);
        assert!(!similar.is_empty());
        assert!(similar.iter().all(|(a, b)| *a != far && *b != far), "what is not alike is not joined");
        for node in &graph.nodes {
            let degree = similar.iter().filter(|(a, b)| *a == node.id || *b == node.id).count();
            assert!(degree <= SIMILAR_PER_NODE, "{degree}");
        }
        let pair = (memory_id(related.0), memory_id(related.1));
        assert!(!similar.iter().any(|(a, b)| (a, b) == (&pair.0, &pair.1) || (b, a) == (&pair.0, &pair.1)));
    }

    #[test]
    fn learning_is_counted_by_the_week_from_monday() {
        // 2026-11-30 was a Monday.
        let monday = 1_795_996_800_000;
        assert_eq!(week_of(monday), monday);
        assert_eq!(week_of(monday - 1), monday - WEEK_MS);
        assert_eq!(week_of(monday + WEEK_MS - 1), monday);
        let kept = item(AgentId::new(), "Kept.", None, monday);
        let change =
            |kind: &str, at, id| MemoryChange { item: id, kind: kind.into(), execution_id: None, at: Timestamp(at) };
        let changes = vec![
            change("added", monday, kept.id),
            change("reinforced", monday + 5, kept.id),
            change("corrected", monday + WEEK_MS, kept.id),
            change("approved", monday + WEEK_MS, kept.id),
            change("proposed", monday + 3 * WEEK_MS, kept.id),
            change("added", monday, MemoryId::new()),
        ];
        let graph = build(Input { items: vec![kept], changes, ..Input::default() }, NOW);
        assert_eq!(
            graph.weeks,
            [
                Week { start: monday, learned: 1, reinforced: 1, corrected: 0 },
                Week { start: monday + WEEK_MS, learned: 1, reinforced: 0, corrected: 1 },
            ]
        );
    }
}

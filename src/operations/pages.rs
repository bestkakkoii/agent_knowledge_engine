//! The agent-facing surface: one call writes a page and one call returns
//! what a task needs. Identifiers, digests, revision numbers, evidence and
//! namespace state are filled in here, never by the caller.

use super::records::{aliases_of, namespace_row, write_batch};
use super::{ACTIONS, Service, Session, authorize};
use crate::error::{Result, invalid, missing};
use crate::hashes_and_random_ids::{self, random_id};
use crate::json::{self, Value};
use crate::record_field_checks;
use crate::section;
use crate::store::{self, EVIDENCE, NAMESPACES, RECORDS, REVISIONS, Reader, Row, SPACES, WriteTxn};
use crate::text_embedding_model::{self, Model};
use crate::text_tokens::{self, estimate_tokens, fill_level};
use crate::time_utc;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

const DEFAULT_SPACE: &str = "main";
/// The source of a page an agent wrote without naming where it came from.
const AGENT_SOURCE: &str = "urn:ake:agent";
const KINDS: &[&str] = &[
    "fact",
    "procedure",
    "decision",
    "experience",
    "failed_approach",
    "constraint",
    "research",
    "concept",
];
/// Kinds agents wrote that the list does not hold, and the one they meant.
const KIND_NAMES: &[(&str, &str)] = &[("finding", "fact"), ("lesson", "experience")];
const RELATIONS: &[&str] = &["depends_on", "contradicts", "supersedes", "related_to"];

/// BM25 term saturation and length normalization.
const K1: f32 = 1.2;
const B: f32 = 0.75;
/// A query stops taking pages that score below this share of its best.
const CUTOFF: f32 = 0.02;
/// Single CJK characters match almost everything; bigrams carry the meaning.
const UNIGRAM: f32 = 0.3;
/// The fewest tokens of a long page worth showing.
const MIN_SHARE: usize = 100;
const MAX_TERMS: usize = 64;
const CANDIDATES: usize = 200;
/// A page this close in meaning to a query may be about it. Against a real
/// corpus the nearest page to an unrelated query scores about 0.2.
const NEAR: f32 = 0.2;
/// The share of a query's weight a page must hold to be offered for its
/// words. Stricter when a ranking by meaning is there to find the pages
/// that say it differently; a question the space cannot answer then
/// returns one page instead of seven.
const COVER: f32 = 0.35;
const COVER_WORDS_ONLY: f32 = 0.15;
/// A page with less of the question's words than this, and less near in
/// meaning, is named instead of shown. Over 200 real questions such pages were
/// 18% of the pages shown and 4% of those opened afterwards.
const WEAK_WORDS: f32 = 0.2;
const WEAK_MEANING: f32 = 0.5;
/// A page this close in meaning, with the middle of the space taken out
/// of both, is named beside a prompt that did not ask for it. Mail and
/// briefs that agents really got scored under 0.35 against pages they had
/// nothing to do with, and 0.37 to 0.63 against the pages they were about.
const SURE: f32 = 0.35;
/// A page far below the nearest one in meaning is not offered.
const NEAR_SHARE: f32 = 0.5;

fn space_of(payload: &Value) -> Result<String> {
    let name = match payload.get("space") {
        None | Some(Value::Null) => DEFAULT_SPACE,
        Some(Value::String(name)) => name.as_str(),
        Some(_) => return Err(invalid("space", "space must be a string.")),
    };
    let valid = !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        });
    if valid {
        Ok(name.to_string())
    } else {
        Err(invalid(
            "space",
            "A space name is 1 to 64 characters of a-z, 0-9, '.', '_' or '-'.",
        ))
    }
}

fn namespace_of(view: &dyn Reader, space: &str) -> Result<Option<String>> {
    view.get(&SPACES, &[space])?
        .map(|row| row.text("namespace_id"))
        .transpose()
}

/// A new space grants its creator every action. Only the owner creates one.
fn create_space(txn: &mut WriteTxn<'_>, session: &Session, space: &str) -> Result<String> {
    if !session.owner_admin {
        return Err(missing("space"));
    }
    let namespace_id = random_id()?;
    let epoch = random_id()?;
    let created = time_utc::now();
    let policy = Value::object([
        ("schema_version", Value::from(1)),
        ("object_type", Value::from("namespace_policy")),
        ("namespace_id", Value::from(namespace_id.as_str())),
        ("policy_revision", Value::from(1)),
        ("default_classification", Value::from("restricted")),
        (
            "grants",
            Value::Array(vec![Value::object([
                ("principal_id", Value::from(session.principal_id.as_str())),
                (
                    "actions",
                    Value::Array(ACTIONS.iter().map(|action| Value::from(*action)).collect()),
                ),
            ])]),
        ),
    ]);
    txn.insert(&Row::new(
        &NAMESPACES,
        vec![
            Value::from(namespace_id.as_str()),
            Value::from(epoch),
            Value::from(1),
            Value::from(0),
            Value::from("restricted"),
            Value::from(policy.canonical()),
            Value::from(0),
            Value::from(created),
        ],
    ))?;
    txn.insert(&Row::new(
        &SPACES,
        vec![Value::from(space), Value::from(namespace_id.as_str())],
    ))?;
    txn.audit(
        Some(&namespace_id),
        &session.principal_id,
        "space_create",
        "{}",
    )?;
    Ok(namespace_id)
}

fn page_key(value: &str) -> Result<()> {
    let count = value.chars().count();
    if (1..=256).contains(&count)
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        Ok(())
    } else {
        Err(invalid(
            "key",
            "A page key is 1 to 256 characters with no whitespace.",
        ))
    }
}

fn text_list(payload: &Value, field: &str, stage: &'static str) -> Result<Vec<String>> {
    match payload.get(field) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                item.as_str()
                    .filter(|text| !text.trim().is_empty())
                    .map(str::to_string)
                    .ok_or_else(|| invalid(stage, format!("{field} holds non-empty strings.")))
            })
            .collect(),
        Some(_) => Err(invalid(stage, format!("{field} must be an array."))),
    }
}

fn count_field(payload: &Value, field: &str, default: i64, min: i64, max: i64) -> Result<usize> {
    let value = match payload.get(field) {
        None | Some(Value::Null) => default,
        Some(value) => value
            .as_i64()
            .ok_or_else(|| invalid("request", format!("{field} must be an integer.")))?,
    };
    Ok(usize::try_from(value.clamp(min, max)).unwrap_or(0))
}

fn head_by_key(view: &dyn Reader, namespace_id: &str, key: &str) -> Result<Option<Row>> {
    Ok(view
        .find(&RECORDS, "key", &[namespace_id, key])?
        .into_iter()
        .next())
}

fn document_of(row: &Row) -> Result<Value> {
    json::parse(row.str("document_json")?.as_bytes())
}

/// Where a page's text came from, as `remember --source` gave it: the
/// source of the evidence its revision cites. None for text an agent wrote.
fn source_of(view: &dyn Reader, namespace_id: &str, document: &Value) -> Result<Option<String>> {
    let cited = document
        .get("citations")
        .and_then(Value::as_array)
        .and_then(|citations| citations.first())
        .and_then(|citation| citation.get("evidence_id"))
        .and_then(Value::as_str);
    let Some(evidence_id) = cited else {
        return Ok(None);
    };
    let Some(row) = view.get(&EVIDENCE, &[namespace_id, evidence_id])? else {
        return Ok(None);
    };
    let source = json::parse(row.str("source_json")?.as_bytes())?;
    Ok(source
        .get("uri")
        .and_then(Value::as_str)
        .filter(|uri| *uri != AGENT_SOURCE)
        .map(str::to_string))
}

fn edge_pairs(document: &Value) -> BTreeSet<(String, String)> {
    document
        .get("dependencies")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|item| {
            Some((
                item.get("relation")?.as_str()?.to_string(),
                item.get("record_id")?.as_str()?.to_string(),
            ))
        })
        .collect()
}

/// The batch every agent write goes through, so one writer path keeps
/// authorization, history and the indexes.
fn commit(
    txn: &mut WriteTxn<'_>,
    caller: &Caller,
    operation: &str,
    namespace_id: &str,
    evidence: Vec<Value>,
    revision: Value,
) -> Result<Value> {
    let namespace = namespace_row(&*txn, namespace_id)?;
    let batch = Value::object([
        ("idempotency_key", Value::from(random_id()?)),
        ("namespace_id", Value::from(namespace_id)),
        (
            "expected_generation_epoch",
            Value::from(namespace.text("epoch")?),
        ),
        (
            "policy_revision",
            Value::from(namespace.integer("policy_revision")?),
        ),
        ("evidence", Value::Array(evidence)),
        ("revisions", Value::Array(vec![revision])),
        ("withdrawals", Value::Array(Vec::new())),
        ("expected_heads", Value::Array(Vec::new())),
        ("read_set", Value::Array(Vec::new())),
    ]);
    write_batch(
        txn,
        &caller.session,
        &caller.request_id,
        operation,
        &batch,
        namespace_id,
        caller.model.as_deref(),
        true,
    )
}

/// Who asked for a write, carried into the writer job.
struct Caller {
    session: Session,
    request_id: String,
    model: Option<Arc<Model>>,
}

impl Caller {
    fn new(service: &Service, session: &Session, request_id: &str) -> Self {
        Self {
            session: session.clone(),
            request_id: request_id.to_string(),
            model: service.model.clone(),
        }
    }
}

/// Write or update the page at `key`. Writing the same content again
/// changes nothing.
pub fn remember(
    service: &Service,
    session: &Session,
    request_id: &str,
    payload: &Value,
) -> Result<Value> {
    json::reject_unknown(
        payload,
        &[
            "space", "key", "title", "kind", "body", "replace", "append", "section", "aliases",
            "links", "source", "reason", "checked", "status",
        ],
        "remember",
    )?;
    let space = space_of(payload)?;
    let key = json::string_field(payload, "key", "remember")?.to_string();
    page_key(&key)?;
    // Text is kept with LF line ends, whatever the writer's system uses.
    let text = |name: &str| {
        payload
            .get(name)
            .and_then(Value::as_str)
            .map(|text| text.replace("\r\n", "\n"))
    };
    let title = text("title").map(|title| title.trim().to_string());
    if title
        .as_ref()
        .is_some_and(|title| title.is_empty() || title.chars().count() > 200)
    {
        return Err(invalid("remember", "A title is 1 to 200 characters."));
    }
    // A body is given whole, or as a change to the body the page has:
    // passages replaced, one section renewed, or text added at the end.
    let part = text("section");
    // What a reader must know before the text: `draft`, `settled: option 1`,
    // `stale: see <key>`. Kept until it is stated again; empty clears it.
    let status = text("status").map(|status| status.trim().to_string());
    if status
        .as_ref()
        .is_some_and(|status| status.chars().count() > 120 || status.contains('\n'))
    {
        return Err(invalid(
            "remember",
            "A status is one line of at most 120 characters.",
        ));
    }
    let change = match (text("body"), payload.get("replace"), text("append")) {
        (Some(body), None, None) => match part {
            Some(heading) => Change::Section(heading, body.trim().to_string()),
            None => Change::Whole(body.trim().to_string()),
        },
        (None, Some(Value::Array(texts)), None) if part.is_none() => {
            let pairs = texts
                .chunks(2)
                .map(|pair| match pair {
                    [Value::String(old), Value::String(new)] if !old.is_empty() => {
                        Some((old.replace("\r\n", "\n"), new.replace("\r\n", "\n")))
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .filter(|pairs| !pairs.is_empty());
            let Some(pairs) = pairs else {
                return Err(invalid(
                    "remember",
                    "replace is [old text, new text], and the old text is not empty.",
                ));
            };
            Change::Replace(pairs)
        }
        (None, None, Some(added)) if part.is_none() && !added.trim().is_empty() => {
            Change::Append(added.trim().to_string())
        }
        (None, None, None) if status.is_some() && part.is_none() => Change::Keep,
        _ => {
            return Err(invalid(
                "remember",
                "Give the body, a replace or an append: one of them.",
            ));
        }
    };
    if let Change::Whole(body) = &change {
        check_body(body)?;
    }
    let partial = !matches!(&change, Change::Whole(_));
    // A whole-body revision replaces stated sets. A partial edit adds to
    // them, with an explicitly empty set clearing the existing values.
    let kind = match payload.get("kind") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let given = value.as_str().unwrap_or_default();
            let known = KIND_NAMES.iter().find(|(name, _)| *name == given);
            Some(known.map_or(given, |(_, kind)| kind).to_string())
        }
    };
    if kind
        .as_ref()
        .is_some_and(|kind| !KINDS.contains(&kind.as_str()))
    {
        return Err(invalid(
            "remember",
            format!("kind is one of: {}.", KINDS.join(", ")),
        ));
    }
    let stated = |field: &str| !matches!(payload.get(field), None | Some(Value::Null));
    let (aliases_stated, links_stated) = (stated("aliases"), stated("links"));
    let mut aliases = text_list(payload, "aliases", "remember")?;
    let mut links = Vec::new();
    for link in payload
        .get("links")
        .and_then(Value::as_array)
        .unwrap_or(&[])
    {
        let relation = json::string_field(link, "relation", "remember")?;
        if !RELATIONS.contains(&relation) {
            return Err(invalid(
                "remember",
                format!("A link relation is one of: {}.", RELATIONS.join(", ")),
            ));
        }
        let target = json::string_field(link, "key", "remember")?;
        if target == key {
            return Err(invalid("remember", "A page cannot link to itself."));
        }
        links.push((relation.to_string(), target.to_string()));
    }
    let source = match payload.get("source") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|text| !text.is_empty())
                .ok_or_else(|| invalid("remember", "source must be a non-empty string."))?
                .to_string(),
        ),
    };
    // How the writer checked the page itself: the command and what it
    // showed, or the source it read. A revision that does not say is
    // unchecked, so text added later never borrows an earlier check.
    let checked = match payload.get("checked") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .map(str::trim)
                .filter(|text| !text.is_empty() && text.chars().count() <= 2048)
                .ok_or_else(|| {
                    invalid(
                        "remember",
                        "checked says how the page was checked, in at most 2048 characters.",
                    )
                })?
                .to_string(),
        ),
    };
    let reason = match payload.get("reason").and_then(Value::as_str) {
        Some(text) if !text.trim().is_empty() => text.trim().to_string(),
        _ => "Remembered by an agent.".to_string(),
    };
    let caller = Caller::new(service, session, request_id);
    let (named_space, named_key) = (space.clone(), key.clone());
    let (outcome, unresolved) =
        service
            .store
            .write(store::request_deadline(service.deadline_ms), move |txn| {
                let namespace_id = match namespace_of(&*txn, &space)? {
                    Some(id) => id,
                    None => create_space(txn, &caller.session, &space)?,
                };
                let existing = head_by_key(&*txn, &namespace_id, &key)?;
                let previous = existing.as_ref().map(document_of).transpose()?;
                let field = |name: &str| previous.as_ref().and_then(|document| document.get(name));
                let (mut dependencies, mut edges) = match &previous {
                    Some(document) if !links_stated || (partial && !links.is_empty()) => (
                        field("dependencies")
                            .and_then(Value::as_array)
                            .map(<[Value]>::to_vec)
                            .unwrap_or_default(),
                        edge_pairs(document),
                    ),
                    _ => (Vec::new(), BTreeSet::new()),
                };
                for (relation, target) in &links {
                    let row = head_by_key(&*txn, &namespace_id, target)?
                        .filter(|row| row.integer("eligible").ok() == Some(1))
                        .ok_or_else(|| {
                            invalid(
                                "remember",
                                format!("Linked page {target} does not exist. Remember it first."),
                            )
                        })?;
                    let record_id = row.text("record_id")?;
                    if edges.insert((relation.clone(), record_id.clone())) {
                        dependencies.push(Value::object([
                            ("record_id", Value::from(record_id)),
                            ("revision_id", Value::from(row.text("head_revision_id")?)),
                            ("relation", Value::from(relation.as_str())),
                        ]));
                    }
                }
                let title = match (title, field("title").and_then(Value::as_str)) {
                    (Some(title), _) => title,
                    (None, Some(title)) => title.to_string(),
                    (None, None) => {
                        return Err(invalid(
                            "remember",
                            format!("{key} is a new page: give it a title."),
                        ));
                    }
                };
                let had = field("body")
                    .and_then(Value::as_str)
                    .map(|body| body.replace("\r\n", "\n"));
                let body = match (change, had) {
                    (Change::Whole(body), _) => body,
                    (Change::Replace(pairs), Some(had)) => replaced(&key, had, &pairs)?,
                    (Change::Section(heading, new), Some(had)) => {
                        renewed(&key, &had, &heading, &new)?
                    }
                    (Change::Keep, Some(had)) => had,
                    (Change::Append(added), Some(had)) => format!("{}\n\n{added}", had.trim_end()),
                    (_, None) => {
                        return Err(invalid(
                            "remember",
                            format!("{key} is a new page: give its whole body."),
                        ));
                    }
                };
                check_body(&body)?;
                let unresolved = relative_links(&body);
                let kind = match (kind, field("kind").and_then(Value::as_str)) {
                    (Some(kind), _) => kind,
                    (None, Some(kind)) => kind.to_string(),
                    (None, None) => "fact".to_string(),
                };
                if let Some(document) = &previous
                    && (!aliases_stated || (partial && !aliases.is_empty()))
                {
                    aliases.extend(aliases_of(document).into_iter().map(String::from));
                }
                if aliases_stated {
                    aliases.sort();
                    aliases.dedup();
                }
                // A revision that names no source keeps the one before it,
                // as it keeps the aliases and links.
                let source = match (&source, &previous) {
                    (Some(uri), _) => Some(uri.clone()),
                    (None, Some(document)) => source_of(&*txn, &namespace_id, document)?,
                    (None, None) => None,
                };
                let status = status.unwrap_or_else(|| {
                    field("status")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                });
                let mut classification =
                    namespace_row(&*txn, &namespace_id)?.text("default_classification")?;
                let (record_id, number, parent) = match (&existing, &previous) {
                    (Some(row), Some(document)) => {
                        let unchanged = row.integer("eligible")? == 1
                            && document.get("title").and_then(Value::as_str)
                                == Some(title.as_str())
                            && document.get("body").and_then(Value::as_str) == Some(body.as_str())
                            && document.get("kind").and_then(Value::as_str) == Some(kind.as_str())
                            && document.get("status").and_then(Value::as_str).unwrap_or("")
                                == status
                            && aliases_of(document) == aliases
                            && edge_pairs(document) == edges
                            && source_of(&*txn, &namespace_id, document)? == source
                            // A check, even one repeated word for word, is
                            // news: its date says when the page was confirmed.
                            && checked.is_none();
                        if unchanged {
                            return Ok((
                                receipt(&space, &key, row.integer("head_number")?, "unchanged"),
                                unresolved,
                            ));
                        }
                        let inherited = json::string_field(document, "classification", "remember")?;
                        classification =
                            record_field_checks::strongest(&classification, inherited)?.to_string();
                        (
                            row.text("record_id")?,
                            row.integer("head_number")? + 1,
                            Value::from(row.text("head_revision_id")?),
                        )
                    }
                    _ => (random_id()?, 1, Value::Null),
                };
                let now = time_utc::now();
                let digest = hashes_and_random_ids::hex_encode(&hashes_and_random_ids::sha256(
                    body.as_bytes(),
                ));
                let evidence_id = random_id()?;
                let (source_kind, source_uri) = match &source {
                    Some(uri) if uri.starts_with("http://") || uri.starts_with("https://") => {
                        ("web", uri.clone())
                    }
                    Some(uri) => ("document", uri.clone()),
                    None => ("observation", AGENT_SOURCE.to_string()),
                };
                let evidence = Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("evidence")),
                    ("namespace_id", Value::from(namespace_id.as_str())),
                    ("evidence_id", Value::from(evidence_id.as_str())),
                    ("classification", Value::from(classification.as_str())),
                    ("body", Value::from(body.as_str())),
                    ("body_sha256", Value::from(digest.as_str())),
                    ("media_type", Value::from("text/markdown; charset=utf-8")),
                    (
                        "source",
                        Value::object([
                            ("kind", Value::from(source_kind)),
                            ("uri", Value::from(source_uri)),
                            ("captured_at", Value::from(now.as_str())),
                            ("source_version", Value::Null),
                        ]),
                    ),
                    ("created_at", Value::from(now.as_str())),
                    ("encoding", Value::from("utf8")),
                ]);
                let mut revision = Value::object([
                    ("schema_version", Value::from(1)),
                    ("object_type", Value::from("revision")),
                    ("namespace_id", Value::from(namespace_id.as_str())),
                    ("record_id", Value::from(record_id)),
                    ("revision_id", Value::from(random_id()?)),
                    ("revision_number", Value::from(number)),
                    ("parent_revision_id", parent),
                    ("key", Value::from(key.as_str())),
                    ("kind", Value::from(kind.as_str())),
                    ("classification", Value::from(classification.as_str())),
                    ("title", Value::from(title.as_str())),
                    ("body", Value::from(body.as_str())),
                    ("body_sha256", Value::from(digest.as_str())),
                    ("compiled", Value::Bool(false)),
                    ("lifecycle", Value::from("active")),
                    ("disputed", Value::Bool(false)),
                    ("superseded_by", Value::Null),
                    (
                        "validation",
                        match &checked {
                            Some(method) => Value::object([
                                ("level", Value::from("source_checked")),
                                ("checked_at", Value::from(now.as_str())),
                                ("method", Value::from(method.as_str())),
                            ]),
                            None => Value::object([
                                ("level", Value::from("unverified")),
                                ("checked_at", Value::Null),
                                ("method", Value::Null),
                            ]),
                        },
                    ),
                    (
                        "applicability",
                        Value::object([
                            ("project_ids", Value::Array(Vec::new())),
                            ("platforms", Value::Array(Vec::new())),
                            ("components", Value::Array(Vec::new())),
                            ("assumptions", Value::Array(Vec::new())),
                            ("valid_from", Value::Null),
                            ("valid_until", Value::Null),
                        ]),
                    ),
                    (
                        "citations",
                        Value::Array(vec![Value::object([
                            ("evidence_id", Value::from(evidence_id.as_str())),
                            ("sha256", Value::from(digest.as_str())),
                            ("relation", Value::from("supports")),
                            ("locator", Value::Null),
                        ])]),
                    ),
                    ("dependencies", Value::Array(dependencies)),
                    ("created_at", Value::from(now.as_str())),
                    ("change_reason", Value::from(reason.as_str())),
                    ("compilation", Value::Null),
                    (
                        "aliases",
                        Value::Array(
                            aliases
                                .iter()
                                .map(|alias| Value::from(alias.as_str()))
                                .collect(),
                        ),
                    ),
                ]);
                if let (false, Value::Object(fields)) = (status.is_empty(), &mut revision) {
                    fields.push(("status".to_string(), Value::from(status)));
                }
                commit(
                    txn,
                    &caller,
                    "remember",
                    &namespace_id,
                    vec![evidence],
                    revision,
                )?;
                Ok((
                    receipt(
                        &space,
                        &key,
                        number,
                        if number == 1 { "created" } else { "updated" },
                    ),
                    unresolved,
                ))
            })?;
    // A page that changed is worth naming again.
    if let Ok(mut hinted) = service.hinted.lock() {
        hinted.used(&named_space, &named_key);
    }
    Ok(match outcome {
        Value::Object(mut fields) if !unresolved.is_empty() => {
            fields.push((
                "unresolved_links".to_string(),
                Value::Array(unresolved.into_iter().map(Value::from).collect()),
            ));
            Value::Object(fields)
        }
        outcome => outcome,
    })
}

/// How a write states the body of a page.
enum Change {
    Whole(String),
    /// Passages of the body the page has, each found once, and their new
    /// text, applied in order and all or none.
    Replace(Vec<(String, String)>),
    /// The heading of a section and the text that replaces what is under it.
    Section(String, String),
    /// Text added at the end of the body the page has.
    Append(String),
    /// The body as it is, for a write that only states the status.
    Keep,
}

fn replaced(key: &str, had: String, pairs: &[(String, String)]) -> Result<String> {
    let mut body = had;
    for (number, (old, new)) in pairs.iter().enumerate() {
        // Which of several pairs failed; nothing to say about a single one.
        let which = if pairs.len() > 1 {
            format!(
                " (pair {} of {}; nothing was written)",
                number + 1,
                pairs.len()
            )
        } else {
            String::new()
        };
        body = match body.matches(old.as_str()).count() {
            1 => body.replacen(old.as_str(), new, 1),
            0 => {
                return Err(invalid(
                    "remember",
                    format!("{key} does not hold the text to replace.{which}"),
                ));
            }
            count => {
                return Err(invalid(
                    "remember",
                    format!(
                        "{key} holds the text to replace {count} times; give more of it, so it \
                         is found once.{which}"
                    ),
                ));
            }
        };
    }
    Ok(body.trim().to_string())
}

/// `had` with the text under one heading replaced. The heading stays, so a
/// new text that repeats it as its first line says it once.
fn renewed(key: &str, had: &str, heading: &str, new: &str) -> Result<String> {
    let section = section::find(key, had, heading)?;
    let line = had[section.whole.start..section.text].trim_end();
    let new = match new.split_once('\n') {
        Some((first, rest)) if first.trim() == line => rest,
        None if new.trim() == line => "",
        _ => new,
    };
    let after = &had[section.whole.end..];
    Ok(format!(
        "{}{line}\n{}\n\n{after}",
        &had[..section.whole.start],
        new.trim(),
    )
    .trim()
    .to_string())
}

fn check_body(body: &str) -> Result<()> {
    if body.is_empty() || body.chars().count() > 200_000 {
        return Err(invalid("remember", "A body is 1 to 200000 characters."));
    }
    Ok(())
}

/// Link targets in a body that are relative to the file it was copied
/// from. A page is read without that file, so they lead nowhere.
fn relative_links(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in body.match_indices("](") {
        let rest = &body[at + 2..];
        let target = rest.split([')', ' ']).next().unwrap_or("");
        if (target.starts_with("../") || target.starts_with("./"))
            && !found.iter().any(|seen| seen == target)
        {
            found.push(target.to_string());
        }
    }
    found
}

fn receipt(space: &str, key: &str, revision: i64, status: &str) -> Value {
    Value::object([
        ("object_type", Value::from("page_receipt")),
        ("space", Value::from(space)),
        ("key", Value::from(key)),
        ("revision", Value::from(revision)),
        ("status", Value::from(status)),
    ])
}

/// Retire the page at `key`. Its history stays; retrieval no longer sees it.
pub fn forget(
    service: &Service,
    session: &Session,
    request_id: &str,
    payload: &Value,
) -> Result<Value> {
    json::reject_unknown(payload, &["space", "key", "reason"], "forget")?;
    let space = space_of(payload)?;
    let key = json::string_field(payload, "key", "forget")?.to_string();
    let reason = json::string_field(payload, "reason", "forget")?
        .trim()
        .to_string();
    if reason.is_empty() {
        return Err(invalid("forget", "A reason is required."));
    }
    let caller = Caller::new(service, session, request_id);
    service
        .store
        .write(store::request_deadline(service.deadline_ms), move |txn| {
            let namespace_id = namespace_of(&*txn, &space)?.ok_or_else(|| missing("space"))?;
            let row = head_by_key(&*txn, &namespace_id, &key)?
                .filter(|row| row.integer("eligible").ok() == Some(1))
                .ok_or_else(|| missing("page"))?;
            let number = row.integer("head_number")? + 1;
            let mut revision = document_of(&row)?;
            let Value::Object(fields) = &mut revision else {
                return Err(crate::error::corrupt("page", "A stored page is malformed."));
            };
            let changes = [
                ("revision_id", Value::from(random_id()?)),
                ("revision_number", Value::from(number)),
                (
                    "parent_revision_id",
                    Value::from(row.text("head_revision_id")?),
                ),
                ("lifecycle", Value::from("revoked")),
                ("change_reason", Value::from(reason.as_str())),
                ("created_at", Value::from(time_utc::now())),
            ];
            for (name, value) in changes {
                match fields.iter_mut().find(|(field, _)| field == name) {
                    Some(slot) => slot.1 = value,
                    None => fields.push((name.to_string(), value)),
                }
            }
            commit(txn, &caller, "forget", &namespace_id, Vec::new(), revision)?;
            Ok(receipt(&space, &key, number, "forgotten"))
        })
}

struct Page {
    record_id: String,
    key: String,
    document: Value,
    revision: i64,
}

impl Page {
    fn field(&self, name: &str) -> &str {
        self.document
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
    }
}

fn load_page(view: &dyn Reader, namespace_id: &str, record_id: &str) -> Result<Option<Page>> {
    let Some(row) = view.get(&RECORDS, &[namespace_id, record_id])? else {
        return Ok(None);
    };
    if row.integer("eligible")? != 1 {
        return Ok(None);
    }
    Ok(Some(Page {
        record_id: record_id.to_string(),
        key: row.text("key")?,
        document: document_of(&row)?,
        revision: row.integer("head_number")?,
    }))
}

/// Links of a page in both directions, by page key. A link to a retired
/// page is not shown.
fn links_of(view: &dyn Reader, namespace_id: &str, page: &Page) -> Result<Vec<Value>> {
    let mut links = Vec::new();
    let outgoing = view.edges_out(namespace_id, &page.record_id)?;
    let incoming = view.edges_in(namespace_id, &page.record_id)?;
    for (direction, edges) in [("out", outgoing), ("in", incoming)] {
        for (relation, other) in edges {
            let Some(row) = view.get(&RECORDS, &[namespace_id, &other])? else {
                continue;
            };
            if row.integer("eligible")? != 1 {
                continue;
            }
            links.push(Value::object([
                ("relation", Value::from(relation)),
                ("key", Value::from(row.text("key")?)),
                ("direction", Value::from(direction)),
            ]));
        }
    }
    Ok(links)
}

/// When and how a revision was checked, if it was.
fn checked_of(document: &Value) -> Option<(&str, &str)> {
    let validation = document.get("validation")?;
    if validation.get("level").and_then(Value::as_str)? == "unverified" {
        return None;
    }
    Some((
        validation
            .get("checked_at")
            .and_then(Value::as_str)
            .unwrap_or(""),
        validation
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or(""),
    ))
}

fn card(view: &dyn Reader, namespace_id: &str, page: &Page, text: String) -> Result<Value> {
    let body_tokens = estimate_tokens(page.field("body"));
    let shown = estimate_tokens(&text);
    let missing = missing_paths(&text);
    let mut card = Value::object([
        ("key", Value::from(page.key.as_str())),
        ("title", Value::from(page.field("title"))),
        ("kind", Value::from(page.field("kind"))),
        ("revision", Value::from(page.revision)),
        (
            "updated",
            Value::from(page.field("created_at").get(..10).unwrap_or("")),
        ),
        ("at", Value::from(page.field("created_at"))),
        ("text", Value::from(text)),
        ("truncated", Value::Bool(shown < body_tokens)),
        (
            "tokens",
            Value::from(i64::try_from(body_tokens).unwrap_or(i64::MAX)),
        ),
        ("via", Value::Null),
        ("links", Value::Array(links_of(view, namespace_id, page)?)),
    ]);
    if let (false, Value::Object(fields)) = (page.field("status").is_empty(), &mut card) {
        fields.push(("status".to_string(), Value::from(page.field("status"))));
    }
    if let (Some((at, method)), Value::Object(fields)) = (checked_of(&page.document), &mut card) {
        fields.push((
            "checked".to_string(),
            Value::object([("at", Value::from(at)), ("method", Value::from(method))]),
        ));
    }
    // Named only when there are any, so a page that cites none reads as it
    // did before.
    if let (false, Value::Object(fields)) = (missing.is_empty(), &mut card) {
        fields.push((
            "missing_paths".to_string(),
            Value::Array(missing.into_iter().map(Value::from).collect()),
        ));
    }
    Ok(card)
}

/// `key@r8` names revision 8 of a page; a plain key names its head.
fn revision_suffix(key: &str) -> (&str, Option<i64>) {
    match key.rsplit_once("@r") {
        Some((name, digits))
            if !name.is_empty()
                && !digits.is_empty()
                && digits.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            (name, digits.parse().ok())
        }
        _ => (key, None),
    }
}

/// An earlier revision of a page, found by following parent revisions from
/// the head. None when the page never had that revision or it expired.
fn earlier_revision(
    view: &dyn Reader,
    namespace_id: &str,
    head: Page,
    number: i64,
) -> Result<Option<Page>> {
    if number == head.revision {
        return Ok(Some(head));
    }
    if number < 1 || number > head.revision {
        return Ok(None);
    }
    let mut document = head.document.clone();
    loop {
        let Some(parent) = document
            .get("parent_revision_id")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            return Ok(None);
        };
        let Some(row) = view.get(&REVISIONS, &[namespace_id, &parent])? else {
            return Ok(None);
        };
        document = document_of(&row)?;
        let found = row.integer("revision_number")?;
        if found == number {
            return Ok(Some(Page {
                record_id: head.record_id,
                key: format!("{}@r{number}", head.key),
                document,
                revision: number,
            }));
        }
        if found < number {
            return Ok(None);
        }
    }
}

/// Full pages by key, and the last pages in key order under a prefix: a
/// log whose keys end in the time is read from its newest end.
pub fn page_get(service: &Service, session: &Session, payload: &Value) -> Result<Value> {
    json::reject_unknown(
        payload,
        &["space", "keys", "under", "last", "section", "outline"],
        "get",
    )?;
    let space = space_of(payload)?;
    let keys = text_list(payload, "keys", "get")?;
    let under = payload.get("under").and_then(Value::as_str);
    if (keys.is_empty() && under.is_none()) || keys.len() > 32 {
        return Err(invalid("get", "Give 1 to 32 page keys."));
    }
    let last = count_field(payload, "last", 10, 1, 32)?;
    let part = payload.get("section").and_then(Value::as_str);
    let outline = payload.get("outline").and_then(Value::as_bool) == Some(true);
    let view = service.store.snapshot();
    let mut pages = Vec::new();
    let mut absent = Vec::new();
    if let Some(namespace_id) = namespace_of(&view, &space)? {
        authorize(&view, session, &namespace_id, "read")?;
        let whole = |entry: Option<Value>, at: Option<i64>| -> Result<Option<Value>> {
            let found = match entry.as_ref().and_then(|entry| entry.get("id")?.as_str()) {
                Some(record_id) => load_page(&view, &namespace_id, record_id)?,
                None => None,
            };
            let found = match (found, at) {
                (Some(page), Some(number)) => earlier_revision(&view, &namespace_id, page, number)?,
                (found, _) => found,
            };
            let Some(page) = found else {
                return Ok(None);
            };
            let body = page.field("body");
            let text = match part {
                Some(wanted) => {
                    let found = section::find(&page.key, body, wanted)?;
                    body[found.whole].trim_end().to_string()
                }
                None if outline => outline_of(body),
                None => body.to_string(),
            };
            let mut shown = card(&view, &namespace_id, &page, text)?;
            let source = source_of(&view, &namespace_id, &page.document)?;
            if let Value::Object(fields) = &mut shown {
                fields.push((
                    "source".to_string(),
                    source.map_or(Value::Null, Value::from),
                ));
                fields.push((
                    "aliases".to_string(),
                    Value::Array(
                        aliases_of(&page.document)
                            .into_iter()
                            .map(Value::from)
                            .collect(),
                    ),
                ));
            }
            Ok(Some(shown))
        };
        for key in &keys {
            let (name, at) = revision_suffix(key);
            match whole(view.catalog_entry(&namespace_id, name)?, at)? {
                Some(shown) => pages.push(shown),
                None => absent.push(Value::from(key.as_str())),
            }
        }
        if let Some(under) = under {
            for (_, entry) in view.catalog_last(&namespace_id, under, last)? {
                pages.extend(whole(Some(entry), None)?);
            }
        }
    } else {
        absent = keys.iter().map(|key| Value::from(key.as_str())).collect();
    }
    if let Ok(mut hinted) = service.hinted.lock() {
        for page in &pages {
            let key = page.get("key").and_then(Value::as_str).unwrap_or("");
            hinted.used(&space, revision_suffix(key).0);
        }
    }
    Ok(Value::object([
        ("object_type", Value::from("pages")),
        ("space", Value::from(space)),
        ("pages", Value::Array(pages)),
        ("missing", Value::Array(absent)),
    ]))
}

/// The headings of a body, each with the size of its section.
fn outline_of(body: &str) -> String {
    section::sections(body)
        .iter()
        .map(|section| {
            format!(
                "{} {} (~{} tokens)",
                "#".repeat(section.level),
                section.heading,
                estimate_tokens(&body[section.whole.clone()])
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn segment_end(rest: &str) -> Option<usize> {
    rest.char_indices()
        .skip(1)
        .find(|(_, ch)| matches!(ch, '.' | '/'))
        .map(|(index, _)| index)
}

/// The table of contents of a space: every page under a key prefix, or one
/// line per group when the listing would not fit the budget.
pub fn index(service: &Service, session: &Session, payload: &Value) -> Result<Value> {
    json::reject_unknown(payload, &["space", "prefix", "budget"], "index")?;
    let space = space_of(payload)?;
    let prefix = payload
        .get("prefix")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let budget = count_field(payload, "budget", 800, 100, 20_000)?;
    let view = service.store.snapshot();
    let mut entries = Vec::new();
    if let Some(namespace_id) = namespace_of(&view, &space)? {
        authorize(&view, session, &namespace_id, "read")?;
        entries = view.catalog(&namespace_id, &prefix, usize::MAX)?;
    }
    let line = |key: &str, entry: &Value| {
        estimate_tokens(key)
            + estimate_tokens(entry.get("title").and_then(Value::as_str).unwrap_or(""))
            + 3
    };
    // Group by the key segment that follows the prefix.
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (position, (key, _)) in entries.iter().enumerate() {
        let rest = &key[prefix.len().min(key.len())..];
        let head = match segment_end(rest) {
            Some(end) => format!("{prefix}{}", &rest[..=end]),
            None => key.clone(),
        };
        groups.entry(head).or_default().push(position);
    }
    let folded = |head: &str| estimate_tokens(head) + 4;
    let mut open: BTreeSet<&str> = groups
        .iter()
        .filter(|(_, members)| members.len() == 1)
        .map(|(head, _)| head.as_str())
        .collect();
    let mut used: usize = groups
        .iter()
        .map(|(head, members)| {
            if members.len() == 1 {
                line(&entries[members[0]].0, &entries[members[0]].1)
            } else {
                folded(head)
            }
        })
        .sum();
    // Open the smallest groups first while the listing still fits.
    let mut by_size = groups
        .iter()
        .filter(|(_, members)| members.len() > 1)
        .collect::<Vec<_>>();
    by_size.sort_by_key(|(_, members)| members.len());
    for (head, members) in by_size {
        let cost: usize = members
            .iter()
            .map(|position| line(&entries[*position].0, &entries[*position].1))
            .sum();
        if used + cost <= budget + folded(head) {
            used = used + cost - folded(head);
            open.insert(head.as_str());
        }
    }
    let mut pages = Vec::new();
    let mut folders = Vec::new();
    let mut spent = 0;
    let mut complete = true;
    for (head, members) in &groups {
        if open.contains(head.as_str()) {
            for position in members {
                let (key, entry) = &entries[*position];
                spent += line(key, entry);
                if spent > budget {
                    complete = false;
                    break;
                }
                pages.push(Value::object([
                    ("key", Value::from(key.as_str())),
                    ("title", entry.get("title").cloned().unwrap_or(Value::Null)),
                    ("kind", entry.get("kind").cloned().unwrap_or(Value::Null)),
                ]));
            }
        } else {
            spent += folded(head);
            if spent > budget {
                complete = false;
            } else {
                folders.push(Value::object([
                    ("prefix", Value::from(head.as_str())),
                    (
                        "pages",
                        Value::from(i64::try_from(members.len()).unwrap_or(i64::MAX)),
                    ),
                ]));
            }
        }
        if !complete {
            break;
        }
    }
    Ok(Value::object([
        ("object_type", Value::from("index")),
        ("space", Value::from(space)),
        ("prefix", Value::from(prefix)),
        (
            "total",
            Value::from(i64::try_from(entries.len()).unwrap_or(i64::MAX)),
        ),
        ("pages", Value::Array(pages)),
        ("groups", Value::Array(folders)),
        ("complete", Value::Bool(complete)),
    ]))
}

/// Words of a question that say nothing about its subject, as the analyzer
/// emits them. They are dropped from queries only; pages index every word.
static FILLER: std::sync::LazyLock<BTreeSet<String>> = std::sync::LazyLock::new(|| {
    text_tokens::tokens(
        "a an the and or but if so than then of to in on for with by at from as into about \
         after before is are was were be been being it its this that these those there their \
         them they i we you our my me us do does did how what why when where which who can \
         could should would will have has had make use using via need want get also both \
         each any all some new old first against",
    )
    .into_iter()
    .collect()
});

struct Term {
    text: String,
    weight: f32,
}

/// Pages read during one recall, each at most once. A page outside the
/// requested key scope counts as absent.
struct Loaded<'a> {
    view: &'a dyn Reader,
    namespace_id: &'a str,
    scope: &'a str,
    /// Projects whose pages are left out.
    avoid: &'a [String],
    /// Keys left out because the asker has seen them.
    seen: &'a HashSet<String>,
    /// Leave out a page that another page replaced. For a page named
    /// unasked: a recall brings the newer page along instead.
    current: bool,
    pages: HashMap<String, Option<Page>>,
}

impl Loaded<'_> {
    fn fetch(&mut self, record_id: &str) -> Result<bool> {
        if !self.pages.contains_key(record_id) {
            let mut page = load_page(self.view, self.namespace_id, record_id)?.filter(|page| {
                page.key.starts_with(self.scope)
                    && !self.seen.contains(&page.key)
                    && !of_projects(&page.key, self.avoid)
            });
            if self.current
                && page.is_some()
                && self
                    .view
                    .edges_in(self.namespace_id, record_id)?
                    .iter()
                    .any(|(relation, _)| relation == "supersedes")
            {
                page = None;
            }
            self.pages.insert(record_id.to_string(), page);
        }
        Ok(self.page(record_id).is_some())
    }

    fn page(&self, record_id: &str) -> Option<&Page> {
        self.pages.get(record_id).and_then(Option::as_ref)
    }
}

/// One query of a recall.
struct Facet {
    terms: Vec<Term>,
    /// Matching pages with their score, best first.
    ranked: Vec<(String, f32)>,
    /// Pages scoring below this are not picked.
    floor: f32,
    /// How far down `ranked` this query has picked.
    next: usize,
}

impl Facet {
    fn new(terms: Vec<Term>, mut ranked: Vec<(String, f32)>, share: f32, least: f32) -> Self {
        ranked.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
        ranked.truncate(CANDIDATES);
        let floor = ranked
            .first()
            .map_or(0.0, |(_, top)| top * share)
            .max(least);
        Self {
            terms,
            ranked,
            floor,
            next: 0,
        }
    }

    /// The best page of this ranking that is not taken yet and is in scope.
    fn pick(
        &mut self,
        taken: &mut BTreeSet<String>,
        loaded: &mut Loaded<'_>,
    ) -> Result<Option<String>> {
        while let Some((record_id, score)) = self.ranked.get(self.next) {
            if *score < self.floor {
                self.next = self.ranked.len();
                break;
            }
            self.next += 1;
            if taken.insert(record_id.clone()) && loaded.fetch(record_id)? {
                return Ok(Some(record_id.clone()));
            }
        }
        Ok(None)
    }
}

/// The terms of one query that the space knows, weighted as shares of the
/// whole query, so a wordy query counts no more than a short one. Words the
/// space has never seen keep their share: a page that matches the rest
/// covers only part of the question.
fn query_terms(
    view: &dyn Reader,
    namespace_id: &str,
    query: &str,
    pages: f32,
) -> Result<Vec<Term>> {
    let mut seen = BTreeSet::new();
    let tokens = text_tokens::tokens(query)
        .into_iter()
        .filter(|token| seen.insert(token.clone()))
        .collect::<Vec<_>>();
    let tokens = tokens
        .into_iter()
        .filter(|token| !FILLER.contains(token))
        .collect::<Vec<_>>();
    let has_bigram = tokens
        .iter()
        .any(|token| text_tokens::is_cjk_term(token) && token.chars().count() > 1);
    let mut terms = Vec::new();
    let mut unknown = 0.0;
    for token in tokens {
        let df = view.term_df(namespace_id, &token)?.max(0) as f32;
        // A term in most pages tells them apart poorly and costs a long scan.
        if pages >= 50.0 && df * 2.0 > pages {
            continue;
        }
        let mut weight = (1.0 + (pages - df + 0.5) / (df + 0.5)).ln();
        if has_bigram && text_tokens::is_cjk_term(&token) && token.chars().count() == 1 {
            weight *= UNIGRAM;
        }
        if df > 0.0 {
            terms.push(Term {
                text: token,
                weight,
            });
        } else {
            unknown += weight;
        }
    }
    terms.sort_by(|left, right| {
        right
            .weight
            .total_cmp(&left.weight)
            .then(left.text.cmp(&right.text))
    });
    terms.truncate(MAX_TERMS);
    let total = terms.iter().map(|term| term.weight).sum::<f32>() + unknown;
    for term in &mut terms {
        term.weight /= total;
    }
    Ok(terms)
}

/// The parts of `body` that say the most about the query, in their
/// original order, within `allowance` tokens.
fn excerpt(body: &str, terms: &[Term], allowance: usize) -> String {
    let blocks = body
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .collect::<Vec<_>>();
    let mut scored = blocks
        .iter()
        .enumerate()
        .map(|(position, block)| {
            let present = text_tokens::tokens(block)
                .into_iter()
                .collect::<BTreeSet<_>>();
            let score: f32 = terms
                .iter()
                .filter(|term| present.contains(&term.text))
                .map(|term| term.weight)
                .sum();
            (position, score)
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
    let mut chosen = BTreeSet::new();
    let mut used = 0;
    for (position, _) in scored {
        let cost = estimate_tokens(blocks[position]) + 1;
        if used + cost > allowance {
            continue;
        }
        used += cost;
        chosen.insert(position);
    }
    if chosen.is_empty() {
        // No block fits whole: cut the best one.
        let Some(first) = blocks.first() else {
            return String::new();
        };
        let mut cut = String::new();
        for ch in first.chars() {
            if estimate_tokens(&cut) + 2 > allowance {
                break;
            }
            cut.push(ch);
        }
        return format!("{cut} …");
    }
    let mut out = String::new();
    let mut previous: Option<usize> = None;
    for position in chosen {
        if !out.is_empty() {
            out.push_str(if previous.is_some_and(|last| last + 1 == position) {
                "\n\n"
            } else {
                "\n…\n"
            });
        }
        out.push_str(blocks[position]);
        previous = Some(position);
    }
    out
}

/// Return the pages a task needs within a token budget.
///
/// Each query is ranked by BM25 over key, title, aliases and body, and the
/// queries take turns picking, so a task stated as several questions gets a
/// page for each instead of several pages on its loudest one. Pages a pick
/// depends on follow it. Short pages come whole and long ones share the
/// rest of the budget, shown by their most relevant paragraphs.
pub fn recall(service: &Service, session: &Session, payload: &Value) -> Result<Value> {
    json::reject_unknown(
        payload,
        &[
            "space",
            "queries",
            "budget",
            "scope",
            "strategy",
            "max_pages",
            "session",
            "avoid",
        ],
        "recall",
    )?;
    // An agent session is pointed to a page once, and a project's agent is
    // not pointed to the pages of another project.
    let session_id = payload
        .get("session")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    let avoid = text_list(payload, "avoid", "recall")?
        .iter()
        .map(|name| project_name(name))
        .collect::<Vec<_>>();
    let mut seen = session_id
        .map(|id| service.hinted.lock().map(|hinted| hinted.shown(id)))
        .transpose()
        .map_err(|_| invalid("recall", "The hint memory is unavailable."))?
        .unwrap_or_default();
    let space = space_of(payload)?;
    let queries = text_list(payload, "queries", "recall")?;
    if queries.is_empty() || queries.len() > 8 {
        return Err(invalid("recall", "Give 1 to 8 queries."));
    }
    let budget = count_field(payload, "budget", 1500, 200, 20_000)?;
    let max_pages = count_field(payload, "max_pages", 8, 1, 30)?;
    let scope = payload.get("scope").and_then(Value::as_str).unwrap_or("");
    let (plain, hint) = match payload.get("strategy").and_then(Value::as_str) {
        None | Some("auto") => (false, false),
        Some("topk") => (true, false),
        Some("hint") => (false, true),
        Some(_) => return Err(invalid("recall", "strategy is auto, topk or hint.")),
    };
    if hint {
        seen.extend(
            service
                .hinted
                .lock()
                .map_err(|_| invalid("recall", "The hint memory is unavailable."))?
                .ignored(&space),
        );
    }
    let view = service.store.snapshot();
    let result = |hits: Vec<Value>, more: Vec<Value>, used: usize, loose: bool| {
        Value::object([
            ("object_type", Value::from("recall_result")),
            ("space", Value::from(space.as_str())),
            ("hits", Value::Array(hits)),
            ("more", Value::Array(more)),
            ("loose", Value::Bool(loose)),
            (
                "used_tokens",
                Value::from(i64::try_from(used).unwrap_or(i64::MAX)),
            ),
            (
                "budget",
                Value::from(i64::try_from(budget).unwrap_or(i64::MAX)),
            ),
        ])
    };
    let Some(namespace_id) = namespace_of(&view, &space)? else {
        return Ok(result(Vec::new(), Vec::new(), 0, false));
    };
    authorize(&view, session, &namespace_id, "read")?;
    // Identifiers are searched by their words, even with a model.
    let meant = queries
        .iter()
        .filter(|query| !identifier(query))
        .collect::<Vec<_>>();
    let model = service
        .model
        .as_ref()
        .filter(|_| !plain && !meant.is_empty());
    let meaning_hint = hint && model.is_some();
    let namespace = namespace_row(&view, &namespace_id)?;
    let pages = namespace.integer("active_records")?.max(1) as f32;
    let average = (view.len_total(&namespace_id)? as f32 / pages).max(1.0);
    let lengths = if meaning_hint {
        HashMap::new()
    } else {
        view.doc_lens(&namespace_id)?
    };
    let cover = if service.model.is_some() && !plain {
        COVER
    } else {
        COVER_WORDS_ONLY
    };
    let mut facets = Vec::new();
    // How well each page fits its best question: the share of the words it
    // holds, and its nearness in meaning.
    let mut held: HashMap<String, f32> = HashMap::new();
    let mut near: HashMap<String, f32> = HashMap::new();
    for query in &queries {
        let terms = query_terms(&view, &namespace_id, query, pages)?;
        // Semantic hints only use these words for excerpts. Their lexical
        // scores were discarded, so there is no need to read the postings.
        if meaning_hint {
            facets.push(Facet::new(terms, Vec::new(), CUTOFF, 0.0));
            continue;
        }
        let mut scores: HashMap<String, f32> = HashMap::new();
        let mut covered: HashMap<String, f32> = HashMap::new();
        for term in &terms {
            for (record_id, tf) in view.postings(&namespace_id, &term.text)? {
                *covered.entry(record_id.clone()).or_insert(0.0) += term.weight;
                let length = lengths
                    .get(&record_id)
                    .filter(|length| **length > 0)
                    .map_or(average, |length| *length as f32);
                let tf = tf as f32;
                *scores.entry(record_id).or_insert(0.0) +=
                    term.weight * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * length / average));
            }
        }
        // A page that holds too little of the question is not an answer to
        // it, however often it repeats the part it holds.
        scores.retain(|record_id, _| covered.get(record_id).is_some_and(|share| *share >= cover));
        for (record_id, share) in covered {
            let best = held.entry(record_id).or_insert(0.0);
            *best = best.max(share);
        }
        facets.push(Facet::new(terms, scores.into_iter().collect(), CUTOFF, 0.0));
    }
    // Every query's terms, for choosing which paragraphs of a page to show.
    let terms = {
        let mut merged: BTreeMap<&str, f32> = BTreeMap::new();
        for facet in &facets {
            for term in &facet.terms {
                *merged.entry(term.text.as_str()).or_insert(0.0) += term.weight;
            }
        }
        merged
            .into_iter()
            .map(|(text, weight)| Term {
                text: text.to_string(),
                weight,
            })
            .collect::<Vec<_>>()
    };
    // Top-k takes all lexical queries as one. Other strategies pick from
    // each query in turn.
    let ranked = if plain {
        let mut merged: HashMap<&str, f32> = HashMap::new();
        for facet in &facets {
            for (record_id, score) in &facet.ranked {
                *merged.entry(record_id.as_str()).or_insert(0.0) += score;
            }
        }
        let mut ranked = merged
            .into_iter()
            .map(|(record_id, score)| (record_id.to_string(), score))
            .collect::<Vec<_>>();
        ranked.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
        ranked
    } else {
        Vec::new()
    };

    // With a model, every query also ranks the pages by meaning. Words find
    // the page that holds an exact name or message; meaning finds the page
    // that says it differently or in another language.
    if let Some(model) = model {
        let vectors = view.vectors(&namespace_id)?;
        let asked = meant
            .iter()
            .map(|query| model.query(query))
            .collect::<Vec<_>>();
        let width = asked.first().map_or(0, Vec::len);
        // A prompt is long and about everything a little, a question
        // asked on purpose is neither: only a hint takes the middle out.
        let (middle, least) = if hint {
            let pages = vectors.iter().map(|(_, packed)| packed.as_slice());
            (text_embedding_model::middle(pages, width), SURE)
        } else {
            (vec![0.0; width], NEAR)
        };
        let by_meaning = asked.iter().map(|vector| {
            let query = text_embedding_model::Query::new(vector, &middle);
            let scores: Vec<(String, f32)> = vectors
                .iter()
                .map(|(record_id, packed)| (record_id.clone(), query.similarity(packed)))
                .collect();
            Facet::new(Vec::new(), scores, NEAR_SHARE, least)
        });
        // A hint is by meaning alone: a long page holds some word of
        // almost any prompt.
        if hint {
            facets.clear();
        }
        // Meaning goes first: with few pages allowed, it is the ranking
        // that more often holds the page a question is about.
        let by_meaning = by_meaning.collect::<Vec<_>>();
        for (record_id, score) in by_meaning.iter().flat_map(|facet| &facet.ranked) {
            let best = near.entry(record_id.clone()).or_insert(0.0);
            *best = best.max(*score);
        }
        facets = by_meaning.into_iter().chain(facets).collect();
    }

    let mut loaded = Loaded {
        view: &view,
        namespace_id: &namespace_id,
        scope,
        avoid: &avoid,
        seen: &seen,
        current: hint,
        pages: HashMap::new(),
    };

    // (record, the page that pulled it in)
    let mut selected: Vec<(String, Option<String>)> = Vec::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    // A query that names a page key gets that page first.
    for query in &queries {
        for word in std::iter::once(query.trim()).chain(query.split_whitespace()) {
            let word = word
                .trim_matches(|ch: char| matches!(ch, ',' | ';' | '"' | '\'' | '(' | ')' | '`'));
            if word.is_empty() || selected.len() >= max_pages {
                continue;
            }
            let Some(entry) = view.catalog_entry(&namespace_id, word)? else {
                continue;
            };
            let Some(record_id) = entry.get("id").and_then(Value::as_str) else {
                continue;
            };
            if !taken.contains(record_id) && loaded.fetch(record_id)? {
                taken.insert(record_id.to_string());
                selected.push((record_id.to_string(), None));
            }
        }
    }
    if plain {
        for (record_id, _) in &ranked {
            if selected.len() >= max_pages {
                break;
            }
            if taken.insert(record_id.clone()) && loaded.fetch(record_id)? {
                selected.push((record_id.clone(), None));
            }
        }
    }
    // The rankings take turns, each taking its best page not yet taken, so
    // every query is served before any gets a second page. A ranking stops
    // once its next page scores too far below its first.
    let mut open = !plain;
    while open && selected.len() < max_pages {
        open = false;
        for facet in &mut facets {
            if selected.len() >= max_pages {
                break;
            }
            if let Some(record_id) = facet.pick(&mut taken, &mut loaded)? {
                selected.push((record_id, None));
                open = true;
            }
        }
    }
    // What a selected page depends on, and what replaced it, comes along.
    if !plain && !hint {
        let mut position = 0;
        while position < selected.len() && selected.len() < max_pages + 4 {
            let record_id = selected[position].0.clone();
            let mut followers = Vec::new();
            for (relation, target) in view.edges_out(&namespace_id, &record_id)? {
                if relation == "depends_on" {
                    followers.push(target);
                }
            }
            for (relation, source) in view.edges_in(&namespace_id, &record_id)? {
                if relation == "supersedes" {
                    followers.push(source);
                }
            }
            let mut added = 0;
            for follower in followers {
                if added == 3 || taken.contains(&follower) {
                    continue;
                }
                taken.insert(follower.clone());
                if loaded.fetch(&follower)? {
                    selected.insert(position + 1 + added, (follower, Some(record_id.clone())));
                    added += 1;
                }
            }
            position += 1;
        }
    }

    // Pack the pages into the budget. Every page gets what it needs up to
    // a common level, so short pages come whole and long ones share what
    // is left. Pages that would get less than a useful excerpt are named
    // instead of shown.
    let mut hits = Vec::new();
    let mut more = Vec::new();
    let brief = |page: &Page| {
        let mut brief = Value::object([
            ("key", Value::from(page.key.as_str())),
            ("title", Value::from(page.field("title"))),
        ]);
        if let (false, Value::Object(fields)) = (page.field("status").is_empty(), &mut brief) {
            fields.push(("status".to_string(), Value::from(page.field("status"))));
        }
        brief
    };
    // A page that barely fits is named, not shown, and the pages that fit
    // get its room. When none fits better, all are shown and the answer
    // says so.
    let weak = |record_id: &String| {
        held.get(record_id).is_none_or(|share| *share < WEAK_WORDS)
            && near
                .get(record_id)
                .is_none_or(|score| *score < WEAK_MEANING)
    };
    let fits = |(record_id, parent): &(String, Option<String>)| {
        !weak(parent.as_ref().unwrap_or(record_id))
    };
    let loose = !hint && !selected.is_empty() && !selected.iter().any(fits);
    if !hint && !loose {
        let (kept, named): (Vec<_>, Vec<_>) = selected.into_iter().partition(fits);
        selected = kept;
        more.extend(
            named
                .iter()
                .filter_map(|(record_id, _)| loaded.page(record_id))
                .map(brief),
        );
        more.reverse();
    }
    let mut packed = selected
        .iter()
        .filter_map(|(record_id, parent)| {
            let page = loaded.page(record_id)?;
            let header = estimate_tokens(&page.key) + estimate_tokens(page.field("title")) + 12;
            Some((page, parent, header, estimate_tokens(page.field("body"))))
        })
        .collect::<Vec<_>>();
    let level = loop {
        let fixed: usize = packed.iter().map(|(_, _, header, _)| header).sum();
        let level = fill_level(
            &packed.iter().map(|(.., body)| *body).collect::<Vec<_>>(),
            budget.saturating_sub(fixed),
        );
        let starved = packed.iter().any(|(.., body)| level < MIN_SHARE.min(*body));
        if !starved || packed.len() <= 1 {
            break level;
        }
        if let Some((page, ..)) = packed.pop() {
            more.push(brief(page));
        }
    };
    more.reverse();
    let mut used = 0;
    for (page, parent, header, _) in packed {
        let body = page.field("body");
        let text = if estimate_tokens(body) <= level {
            body.to_string()
        } else {
            excerpt(body, &terms, level)
        };
        used += header + estimate_tokens(&text);
        let mut shown = card(&view, &namespace_id, page, text)?;
        if let (Some(parent), Value::Object(fields)) = (parent, &mut shown)
            && let Some(source) = loaded.page(parent)
            && let Some(slot) = fields.iter_mut().find(|(name, _)| name == "via")
        {
            slot.1 = Value::from(source.key.as_str());
        }
        hits.push(shown);
    }
    // A page shown because another links to it already says so; the link
    // back would only repeat it.
    let shown = hits
        .iter()
        .filter_map(|hit| hit.get("key").and_then(Value::as_str).map(str::to_string))
        .collect::<BTreeSet<_>>();
    for hit in &mut hits {
        if let Value::Object(fields) = hit
            && let Some((_, Value::Array(links))) =
                fields.iter_mut().find(|(name, _)| name == "links")
        {
            links.retain(|link| {
                link.get("direction").and_then(Value::as_str) != Some("in")
                    // The title line of a replaced page says what replaced it.
                    || link.get("relation").and_then(Value::as_str) == Some("supersedes")
                    || !link
                        .get("key")
                        .and_then(Value::as_str)
                        .is_some_and(|key| shown.contains(key))
            });
        }
    }
    // Name what else matched, so the caller can ask for it.
    let mut rest = Vec::new();
    if plain {
        for (record_id, _) in &ranked {
            if more.len() + rest.len() >= 5 {
                break;
            }
            if taken.insert(record_id.clone()) && loaded.fetch(record_id)? {
                rest.push(record_id.clone());
            }
        }
    }
    let mut open = !plain;
    while open {
        open = false;
        for facet in &mut facets {
            if more.len() + rest.len() >= 5 {
                break;
            }
            if let Some(record_id) = facet.pick(&mut taken, &mut loaded)? {
                rest.push(record_id);
                open = true;
            }
        }
    }
    more.extend(
        rest.iter()
            .filter_map(|record_id| loaded.page(record_id))
            .map(brief),
    );
    if hint || session_id.is_some() {
        let named = hits
            .iter()
            .chain(&more)
            .take(max_pages)
            .filter_map(|page| page.get("key").and_then(Value::as_str).map(str::to_string))
            .collect::<Vec<_>>();
        let mut hinted = service
            .hinted
            .lock()
            .map_err(|_| invalid("recall", "The hint memory is unavailable."))?;
        if hint {
            for key in &named {
                hinted.named(&space, key);
            }
        }
        if let Some(id) = session_id {
            hinted.add(id, named);
        }
    }
    Ok(result(hits, more, used, loose))
}

/// The paths of this host that shown text names and that are gone: a page
/// that cites a folder someone deleted says so where it is read. Only
/// drive paths (`C:/x`, `C:\x`) are looked at, on Windows, and a few per
/// page. A path may hold spaces, so a path is gone only when no reading of
/// it exists: its first word, or it with each of the words that follow up
/// to a quote, a bracket or punctuation that ends it. The first word is
/// named.
fn missing_paths(text: &str) -> Vec<String> {
    const MOST: usize = 8;
    const WORDS: usize = 6;
    if !cfg!(windows) {
        return Vec::new();
    }
    // What ends a path, in ASCII and full-width text.
    let ends = |ch: char| {
        matches!(
            ch,
            '\n' | '\r'
                | '\t'
                | '`'
                | '"'
                | '\''
                | '('
                | ')'
                | '<'
                | '>'
                | '['
                | ']'
                | ','
                | ';'
                | '|'
                | '*'
                | '?'
                | '{'
                | '$'
                | '%'
        ) || matches!(
            ch,
            '（' | '）'
                | '「'
                | '」'
                | '『'
                | '』'
                | '【'
                | '】'
                | '《'
                | '》'
                | '〈'
                | '〉'
                | '、'
                | '，'
                | '。'
                | '；'
                | '：'
                | '！'
                | '？'
                | '“'
                | '”'
                | '‘'
                | '’'
        )
    };
    // What a sentence may put after a path.
    let trim = |path: &str| path.trim_end_matches(['.', ':', '!', ' ']).to_string();
    let chars = text.char_indices().collect::<Vec<_>>();
    let mut checked: Vec<String> = Vec::new();
    let mut missing = Vec::new();
    for (position, &(at, ch)) in chars.iter().enumerate() {
        let starts = ch.is_ascii_alphabetic()
            && chars
                .get(position + 1)
                .is_some_and(|(_, next)| *next == ':')
            && chars
                .get(position + 2)
                .is_some_and(|(_, next)| matches!(next, '/' | '\\'))
            && chars
                .get(position + 3)
                .is_some_and(|(_, next)| !next.is_whitespace() && !ends(*next))
            && (position == 0 || !chars[position - 1].1.is_alphanumeric());
        if !starts {
            continue;
        }
        let rest = &text[at..];
        let span = rest.find(ends).map_or(rest, |end| &rest[..end]);
        // A pattern or a placeholder (`demo-*`, `<id>`, `{name}`, `$HOME`)
        // names no one path.
        if rest[span.len()..]
            .chars()
            .next()
            .is_some_and(|next| matches!(next, '*' | '?' | '<' | '{' | '$' | '%'))
        {
            continue;
        }
        // Each reading: up to the end of its first word, its second, ...
        let mut readings = Vec::new();
        let mut words = 0;
        for (index, piece) in span.char_indices() {
            if piece == ' ' && index > 0 && !span[..index].ends_with(' ') {
                readings.push(trim(&span[..index]));
                words += 1;
                if words == WORDS {
                    break;
                }
            }
        }
        if words < WORDS {
            readings.push(trim(span));
        }
        readings.retain(|reading| reading.len() > 3);
        readings.dedup();
        let Some(first) = readings.first().cloned() else {
            continue;
        };
        if checked.contains(&first) {
            continue;
        }
        if checked.len() == MOST {
            break;
        }
        checked.push(first.clone());
        if !readings.iter().any(|reading| Path::new(reading).exists()) {
            missing.push(first);
        }
    }
    missing
}

/// Whether a query is one identifier: a single word of 6 or more letters,
/// digits and `_ - . :` that holds a digit, such as `msg_c03d3278a9cb`,
/// `456ae20` or `item-344`.
fn identifier(query: &str) -> bool {
    let word = query.trim();
    word.chars().count() >= 6
        && word.chars().any(|ch| ch.is_ascii_digit())
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':'))
}

/// A project name as page keys spell it: `Demo_Engine` is `demo-engine`.
fn project_name(name: &str) -> String {
    name.trim().to_lowercase().replace('_', "-")
}

/// Whether a page belongs to one of `projects`: its first or second key
/// segment names it (`shop.x`, `art.shop.x`), or ends with its name, as
/// the memory a harness keeps per repository does
/// (`memory.d--repositories-shop.x`).
fn of_projects(key: &str, projects: &[String]) -> bool {
    key.split('.').take(2).any(|segment| {
        let segment = project_name(segment);
        projects.iter().any(|project| {
            segment == *project
                || segment
                    .strip_suffix(project.as_str())
                    .is_some_and(|rest| rest.ends_with('-'))
        })
    })
}

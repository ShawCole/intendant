//! WP6 — Unified search and the command menu (specification
//! pass S04, with its discovery and observation amendments).
//!
//! Evaluation runs over stored state at query time: the index is
//! the stored records themselves, read fresh for every query, so
//! index freshness is zero and a result can never be a mixture of
//! two states of one item. Permission filtering happens before
//! ranking and counting, always: a searcher cannot infer an
//! inaccessible item from results, snippets, facet counts, or
//! ordering.
//!
//! Matching is start-of-word prefix matching, case- and
//! accent-insensitive, with no stemming and no wildcards; quoted
//! phrases match as a contiguous phrase-prefix. The structured
//! operators are the published name-colon-value set (type, status,
//! priority, assignee, author, tag, inbox, from, to) plus this
//! build's documented date operators (due, created), with OR
//! within an operator, a minus exclusion form, and case-insensitive
//! operator names. A query is validated as a whole before anything
//! is evaluated.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchScope {
    Workspace,
    ItemType(String),
    Folder(crate::Id),
    Space(crate::Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSort {
    Relevance,
    ModifiedDesc,
    CreatedDesc,
}

#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub text: String,
    pub scope: SearchScope,
    pub sort: SearchSort,
    pub page_size: Option<usize>,
    pub page_token: Option<String>,
    pub include_related: bool,
}

impl Default for SearchQuery {
    fn default() -> Self {
        SearchQuery {
            text: String::new(),
            scope: SearchScope::Workspace,
            sort: SearchSort::Relevance,
            page_size: None,
            page_token: None,
            include_related: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub item: crate::Item,
    pub snippet: Option<String>,
    /// True when the result arrived through one-hop link expansion
    /// rather than matching itself.
    pub related: bool,
    /// The field the match came from, by name.
    pub matched_field: String,
}

#[derive(Debug, Clone)]
pub struct Facet {
    pub name: String,
    pub values: Vec<(String, usize)>,
}

#[derive(Debug, Clone)]
pub struct SearchResponse {
    pub results: Vec<SearchResult>,
    pub facets: Vec<Facet>,
    pub next_page_token: Option<String>,
    /// Set when the query is well-formed but cannot match anything
    /// (contradictory conditions), explaining why.
    pub explanation: Option<String>,
}

// ------------------------------------------------------------ text utils

/// Case- and accent-folding for matching. Snippets always preserve
/// the stored text; only matching folds.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => {
                out.push('a')
            }
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => out.push('i'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => out.push('u'),
            'ý' | 'ÿ' | 'Ý' => out.push('y'),
            'ñ' | 'Ñ' => out.push('n'),
            'ç' | 'Ç' => out.push('c'),
            'ß' => out.push_str("ss"),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            other => out.extend(other.to_lowercase()),
        }
    }
    out
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect()
}

/// Start-of-word prefix match: the term is a prefix of some word.
fn term_matches_text(term: &str, text: &str) -> bool {
    let term = fold(term);
    if term.is_empty() {
        return false;
    }
    words(text).iter().any(|w| w.starts_with(&term))
}

/// Phrase-prefix match: a contiguous run of words where each
/// phrase word is a prefix of the corresponding text word.
fn phrase_matches_text(phrase: &[String], text: &str) -> bool {
    if phrase.is_empty() {
        return false;
    }
    let text_words = words(text);
    if phrase.len() > text_words.len() {
        return false;
    }
    text_words.windows(phrase.len()).any(|window| {
        phrase
            .iter()
            .zip(window.iter())
            .all(|(p, w)| w.starts_with(&fold(p)))
    })
}

fn snippet_around(text: &str, needle: &str, bound: usize) -> Option<String> {
    // Locate the match in folded space, then express the window in
    // original-text characters. Folding is character-wise except
    // for a few expansions, so the folded character index is the
    // original character index for snippet purposes.
    let folded = fold(text);
    let needle = fold(needle);
    let byte_pos = folded.find(&needle)?;
    let char_pos = folded[..byte_pos].chars().count();
    let needle_chars = needle.chars().count();
    let start = char_pos.saturating_sub(bound / 3);
    let take = needle_chars + bound / 2 + bound / 3;
    let total = text.chars().count();
    let mut snippet: String = text.chars().skip(start).take(take).collect();
    if start > 0 {
        snippet = format!("…{snippet}");
    }
    if start + take < total {
        snippet.push('…');
    }
    Some(snippet)
}

// ------------------------------------------------------------- parsing

#[derive(Debug, Clone, PartialEq, Eq)]
enum Clause {
    Type(Vec<String>),
    Status(Vec<String>),
    Priority(Vec<String>),
    Tag(Vec<String>),
    Assignee(Vec<crate::Id>),
    Author(Vec<crate::Id>),
    Inbox(String),
    Due(String, String), // (operator, date) operator in {"", "<", ">"}
    Created(String, String),
}

#[derive(Debug, Default)]
struct ParsedQuery {
    terms: Vec<String>,
    phrases: Vec<Vec<String>>,
    clauses: Vec<Clause>,
    excluded_terms: Vec<String>,
    excluded_phrases: Vec<Vec<String>>,
    excluded_clauses: Vec<Clause>,
    /// Free-text fallback words from people clauses whose value did
    /// not resolve to a member (the published syntax's fallback).
    fallback_terms: Vec<String>,
    people_names: std::collections::HashSet<String>,
    contradiction: Option<String>,
}

const OPERATORS: [&str; 11] = [
    "type", "status", "priority", "assignee", "author", "tag", "inbox", "from", "to", "due",
    "created",
];

fn tokenise_query(text: &str) -> Vec<(bool, String)> {
    // Returns (is_phrase, token) pairs; quotes group phrases.
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quoted = String::new();
    for ch in text.chars() {
        if ch == '"' {
            if in_quotes {
                out.push((true, std::mem::take(&mut quoted)));
                in_quotes = false;
            } else {
                if !current.trim().is_empty() {
                    out.push((false, current.trim().to_string()));
                }
                current.clear();
                in_quotes = true;
            }
        } else if in_quotes {
            quoted.push(ch);
        } else if ch.is_whitespace() {
            if !current.trim().is_empty() {
                out.push((false, current.trim().to_string()));
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if in_quotes {
        // An unbalanced quote is a whole-query validation error,
        // handled by the caller through the marker token.
        out.push((true, "\u{1}UNBALANCED".to_string()));
    }
    if !current.trim().is_empty() {
        out.push((false, current.trim().to_string()));
    }
    out
}

impl<S: Store> Domain<S> {
    fn resolve_person(
        &self,
        workspace_id: crate::Id,
        value: &str,
    ) -> DomainResult<Option<crate::Id>> {
        let needle = fold(value.trim());
        let memberships = self.active_memberships(workspace_id)?;
        for membership in memberships {
            if let Some(user) = self.user_by_id(membership.user_id)? {
                if fold(&user.display_name) == needle || fold(&user.email) == needle {
                    return Ok(Some(user.id));
                }
            }
        }
        Ok(None)
    }

    fn choice_option_labels(
        &self,
        workspace_id: crate::Id,
        definition_name: &str,
    ) -> DomainResult<Vec<String>> {
        let all: Vec<crate::PropertyDefinition> = self.scan(coll::DEFINITIONS, "")?;
        let mut labels = Vec::new();
        for def in all {
            if def.workspace_id == workspace_id
                && def.state != crate::DefinitionState::Deleted
                && fold(&def.name) == fold(definition_name)
            {
                for option in &def.options {
                    labels.push(option.label.clone());
                }
            }
        }
        Ok(labels)
    }

    fn parse_query(&self, ctx: &ActorContext, text: &str) -> DomainResult<ParsedQuery> {
        let mut parsed = ParsedQuery::default();
        let tokens = tokenise_query(text);
        let mut include_values: Vec<(String, String)> = Vec::new();
        let mut exclude_values: Vec<(String, String)> = Vec::new();
        for (is_phrase, token) in tokens {
            if token == "\u{1}UNBALANCED" {
                return Err(DomainError::validation("unbalanced quotation in query"));
            }
            if is_phrase {
                let phrase_words = words(&token);
                if !phrase_words.is_empty() {
                    parsed.phrases.push(phrase_words);
                }
                continue;
            }
            let (excluded, body) = match token.strip_prefix('-') {
                Some(rest) if !rest.is_empty() => (true, rest.to_string()),
                _ => (false, token.clone()),
            };
            if let Some((name, value)) = body.split_once(':') {
                let op = fold(name);
                if OPERATORS.contains(&op.as_str()) {
                    if excluded {
                        exclude_values.push((op, value.to_string()));
                    } else {
                        include_values.push((op, value.to_string()));
                    }
                    continue;
                }
            }
            // Plain terms tokenise exactly as document text
            // does: a hyphenated or punctuated term contributes
            // one term per word, so query tokenisation can never
            // disagree with the tokenisation of what it searches.
            if excluded {
                for word in words(&body) {
                    parsed.excluded_terms.push(word);
                }
            } else {
                for word in words(&body) {
                    parsed.terms.push(word);
                }
            }
        }
        // Structured clauses, with OR within an operator.
        let build = |pairs: &[(String, String)],
                     parsed: &mut ParsedQuery|
         -> DomainResult<Vec<Clause>> {
            let mut clauses: Vec<Clause> = Vec::new();
            let mut by_op: std::collections::HashMap<String, Vec<String>> =
                std::collections::HashMap::new();
            for (op, value) in pairs {
                by_op.entry(op.clone()).or_default().push(value.clone());
            }
            for (op, values) in by_op {
                match op.as_str() {
                    "type" => {
                        let mut types = Vec::new();
                        for value in &values {
                            let known = Self::known_item_types()
                                .iter()
                                .find(|t| fold(t) == fold(value));
                            match known {
                                Some(t) => types.push(t.to_string()),
                                None => {
                                    return Err(DomainError::validation(format!(
                                        "unknown item type in clause: {value}"
                                    )))
                                }
                            }
                        }
                        clauses.push(Clause::Type(types));
                    }
                    "status" | "priority" => {
                        let def_name = if op == "status" { "Status" } else { "Priority" };
                        let labels = self.choice_option_labels(ctx.workspace_id, def_name)?;
                        let mut resolved = Vec::new();
                        for value in &values {
                            // A value matches an option label in
                            // full, or in slug form (the label with
                            // spaces as hyphens), so multi-word
                            // options stay addressable in a
                            // whitespace-tokenised syntax.
                            match labels.iter().find(|l| {
                                fold(l) == fold(value) || fold(l).replace(' ', "-") == fold(value)
                            }) {
                                Some(label) => resolved.push(label.clone()),
                                None => {
                                    return Err(DomainError::validation(format!(
                                        "unknown {def_name} value in clause: {value}"
                                    )))
                                }
                            }
                        }
                        if op == "status" {
                            clauses.push(Clause::Status(resolved));
                        } else {
                            clauses.push(Clause::Priority(resolved));
                        }
                    }
                    "tag" => {
                        let all: Vec<crate::Tag> = self.scan(coll::TAGS, "")?;
                        let mut resolved = Vec::new();
                        for value in &values {
                            let needle = value.trim().to_lowercase();
                            match all.iter().find(|t| {
                                t.workspace_id == ctx.workspace_id && t.normalised == needle
                            }) {
                                Some(tag) => resolved.push(tag.label.clone()),
                                None => {
                                    return Err(DomainError::validation(format!(
                                        "unknown tag in clause: {value}"
                                    )))
                                }
                            }
                        }
                        clauses.push(Clause::Tag(resolved));
                    }
                    "assignee" | "author" | "from" | "to" => {
                        let mut ids = Vec::new();
                        for value in &values {
                            parsed.people_names.insert(fold(value));
                            match self.resolve_person(ctx.workspace_id, value)? {
                                Some(id) => ids.push(id),
                                None => {
                                    // Unreadable people values fall
                                    // back to plain words.
                                    parsed.fallback_terms.push(value.clone());
                                }
                            }
                        }
                        if !ids.is_empty() {
                            if op == "assignee" || op == "to" {
                                clauses.push(Clause::Assignee(ids));
                            } else {
                                clauses.push(Clause::Author(ids));
                            }
                        }
                    }
                    "inbox" => {
                        for value in &values {
                            let v = fold(value);
                            match v.as_str() {
                                "pending" | "done" | "snoozed" | "unseen" | "seen" => {
                                    clauses.push(Clause::Inbox(v));
                                }
                                _ => {
                                    return Err(DomainError::validation(format!(
                                        "unknown inbox state in clause: {value}"
                                    )))
                                }
                            }
                        }
                    }
                    "due" | "created" => {
                        for value in &values {
                            let (operator, date) = if let Some(rest) = value.strip_prefix('<') {
                                ("<".to_string(), rest.to_string())
                            } else if let Some(rest) = value.strip_prefix('>') {
                                (">".to_string(), rest.to_string())
                            } else {
                                (String::new(), value.clone())
                            };
                            if !crate::properties::valid_calendar_date(&date) {
                                return Err(DomainError::validation(format!(
                                    "unparseable date in clause: {value}"
                                )));
                            }
                            if op == "due" {
                                clauses.push(Clause::Due(operator, date));
                            } else {
                                clauses.push(Clause::Created(operator, date));
                            }
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Ok(clauses)
        };
        parsed.clauses = build(&include_values, &mut parsed)?;
        parsed.excluded_clauses = build(&exclude_values, &mut parsed)?;
        if parsed.people_names.len() > self.config.search_people_name_cap {
            return Err(DomainError::validation(format!(
                "at most {} distinct names may appear across the people operators",
                self.config.search_people_name_cap
            )));
        }
        // Contradictions: the same value included and excluded for
        // one operator cannot both hold.
        for clause in &parsed.clauses {
            for excluded in &parsed.excluded_clauses {
                let clash = match (clause, excluded) {
                    (Clause::Type(a), Clause::Type(b)) => a.iter().any(|v| b.contains(v)),
                    (Clause::Status(a), Clause::Status(b)) => a.iter().any(|v| b.contains(v)),
                    (Clause::Tag(a), Clause::Tag(b)) => a.iter().any(|v| b.contains(v)),
                    _ => false,
                };
                if clash {
                    parsed.contradiction = Some(
                        "the query includes and excludes the same value, so no item can match"
                            .to_string(),
                    );
                }
            }
        }
        // The clause cap: fifty distinct terms in total, phrases
        // counting toward the same total.
        let mut distinct: std::collections::HashSet<String> = std::collections::HashSet::new();
        for term in parsed
            .terms
            .iter()
            .chain(parsed.fallback_terms.iter())
            .chain(parsed.excluded_terms.iter())
        {
            distinct.insert(fold(term));
        }
        for phrase in parsed.phrases.iter().chain(parsed.excluded_phrases.iter()) {
            for word in phrase {
                distinct.insert(fold(word));
            }
        }
        let total = distinct.len() + parsed.clauses.len() + parsed.excluded_clauses.len();
        if total > self.config.search_clause_cap {
            return Err(DomainError::validation(format!(
                "query exceeds the maximum of {} distinct terms",
                self.config.search_clause_cap
            )));
        }
        Ok(parsed)
    }

    // ------------------------------------------------------- matching

    /// The searchable text fields of one item, by rank class:
    /// title, property/tag text, body text, extracted text, and
    /// linked labels.
    fn item_fields(&self, ctx: &ActorContext, item: &crate::Item) -> DomainResult<ItemFields> {
        let mut fields = ItemFields {
            title: item.title.clone(),
            property_text: Vec::new(),
            body_text: Vec::new(),
            extracted_text: Vec::new(),
            linked_labels: Vec::new(),
            choice_labels: Vec::new(),
            person_ids: Vec::new(),
            due_dates: Vec::new(),
            tag_labels: Vec::new(),
        };
        // Properties: values are read under the item's own access;
        // the caller has already established the searcher can open
        // the item, so all of its properties are readable fields.
        let definitions = self.definitions_for_item(item)?;
        for definition in &definitions {
            let key = format!("{}:{}", item.id.to_hex(), definition.id.to_hex());
            let stored: Option<crate::Value> = self.load(coll::PROP_VALUES, &key)?;
            let value = stored.or_else(|| definition.default.clone());
            if let Some(value) = value {
                match &value {
                    crate::Value::Text(text) => fields.property_text.push(text.clone()),
                    crate::Value::Choice(ids) => {
                        for id in ids {
                            if let Some(option) = definition.options.iter().find(|o| &o.id == id) {
                                fields.choice_labels.push(option.label.clone());
                            }
                        }
                    }
                    crate::Value::Person(ids) => fields.person_ids.extend(ids.iter().copied()),
                    crate::Value::Date(date) => {
                        fields.property_text.push(date.clone());
                        if definition.name == "Due Date" {
                            fields.due_dates.push(date.clone());
                        }
                    }
                    crate::Value::Number(n) => fields.property_text.push(n.to_string()),
                    crate::Value::DateTime(ts) => fields.property_text.push(ts.to_string()),
                    crate::Value::Bool(b) => fields.property_text.push(b.to_string()),
                    crate::Value::ItemRef(_) => {}
                }
            }
        }
        for tag in self.tags_of_item(item.id)? {
            fields.tag_labels.push(tag.label);
        }
        if item.item_type == "Document" {
            if let Some(record) =
                self.load::<crate::documents::DocumentRecord>(coll::DOCUMENTS, &item.id.to_hex())?
            {
                fields.body_text.push(record.body.plain_text());
            }
        }
        if item.item_type == "Message" {
            if let Some(record) =
                self.load::<crate::messaging::Message>(coll::MESSAGES, &item.id.to_hex())?
            {
                if !record.deleted {
                    fields.body_text.push(record.body.plain_text());
                }
            }
        }
        if item.item_type == "File" {
            if let Some(record) = self.load::<crate::FileRecord>(coll::FILES, &item.id.to_hex())? {
                if let Some(text) = record.extracted_text {
                    fields.extracted_text.push(text);
                }
            }
        }
        // Linked labels, one hop in either direction.
        let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
        for link in links {
            if link.workspace_id != ctx.workspace_id || link.state != crate::LinkState::Live {
                continue;
            }
            let other = match (&link.source, &link.target) {
                (crate::Endpoint::Item(src), crate::Endpoint::Item(tgt)) if *src == item.id => {
                    Some(*tgt)
                }
                (crate::Endpoint::Item(src), crate::Endpoint::Item(tgt)) if *tgt == item.id => {
                    Some(*src)
                }
                _ => None,
            };
            if let Some(other_id) = other {
                if let Some(other_item) = self.item_by_id(other_id)? {
                    if !other_item.deleted {
                        fields.linked_labels.push(other_item.title);
                    }
                }
            }
        }
        Ok(fields)
    }

    fn clause_matches(
        &self,
        ctx: &ActorContext,
        item: &crate::Item,
        fields: &ItemFields,
        clause: &Clause,
    ) -> DomainResult<bool> {
        Ok(match clause {
            Clause::Type(types) => types.iter().any(|t| t == &item.item_type),
            Clause::Status(labels) | Clause::Priority(labels) => labels
                .iter()
                .any(|l| fields.choice_labels.iter().any(|c| fold(c) == fold(l))),
            Clause::Tag(labels) => labels
                .iter()
                .any(|l| fields.tag_labels.iter().any(|t| fold(t) == fold(l))),
            Clause::Assignee(ids) => ids.iter().any(|id| fields.person_ids.contains(id)),
            Clause::Author(ids) => ids.contains(&item.owner_id),
            Clause::Inbox(state) => {
                let entries: Vec<crate::InboxEntry> = self.scan(coll::INBOX, "")?;
                entries.iter().any(|e| {
                    e.member_id == ctx.user_id
                        && e.target_item_id == item.id
                        && match state.as_str() {
                            "pending" => e.triage == crate::TriageState::Pending,
                            "done" => e.triage == crate::TriageState::Done,
                            "snoozed" => e.triage == crate::TriageState::Snoozed,
                            "unseen" => e.seen == crate::SeenState::Unseen,
                            "seen" => e.seen == crate::SeenState::Seen,
                            _ => false,
                        }
                })
            }
            Clause::Due(operator, date) => fields
                .due_dates
                .iter()
                .any(|d| compare_date(d, operator, date)),
            Clause::Created(operator, date) => {
                let day_start = date_day_start(date);
                let day_end = day_start + 86_400_000;
                match operator.as_str() {
                    "<" => item.created_at < day_start,
                    ">" => item.created_at >= day_end,
                    _ => item.created_at >= day_start && item.created_at < day_end,
                }
            }
        })
    }

    // --------------------------------------------------------- search

    pub fn search(&self, ctx: &ActorContext, query: &SearchQuery) -> DomainResult<SearchResponse> {
        let text = query.text.trim();
        // An empty query returns the recent list, never the whole
        // workspace.
        if text.is_empty() && query.scope == SearchScope::Workspace {
            let recent = self.recent_list(ctx)?;
            return Ok(SearchResponse {
                results: recent
                    .into_iter()
                    .map(|item| SearchResult {
                        item,
                        snippet: None,
                        related: false,
                        matched_field: "recent".to_string(),
                    })
                    .collect(),
                facets: Vec::new(),
                next_page_token: None,
                explanation: None,
            });
        }
        let parsed = self.parse_query(ctx, text)?;
        if let Some(explanation) = &parsed.contradiction {
            return Ok(SearchResponse {
                results: Vec::new(),
                facets: Vec::new(),
                next_page_token: None,
                explanation: Some(explanation.clone()),
            });
        }
        // Scope resolution: an inaccessible scope is an error,
        // never a silent switch to the whole workspace.
        match &query.scope {
            SearchScope::Workspace => {}
            SearchScope::ItemType(t) => {
                if !Self::known_item_types().contains(&t.as_str()) {
                    return Err(DomainError::validation(format!(
                        "unknown item type scope: {t}"
                    )));
                }
            }
            SearchScope::Folder(folder_id) => {
                match self.load::<crate::Folder>(coll::FOLDERS, &folder_id.to_hex())? {
                    Some(folder) if folder.workspace_id == ctx.workspace_id => {}
                    _ => return Err(DomainError::validation("folder scope is not accessible")),
                }
            }
            SearchScope::Space(space_id) => match self.space_by_id(*space_id)? {
                Some(space) if space.workspace_id == ctx.workspace_id => {}
                _ => return Err(DomainError::validation("space scope is not accessible")),
            },
        }
        // Candidates: the workspace's items, permission-filtered
        // BEFORE any matching, ranking, or counting.
        let mut items = self.items_in_workspace(ctx.workspace_id)?;
        items.retain(|item| !item.deleted);
        let mut candidates = Vec::new();
        for item in items {
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                continue;
            }
            let in_scope = match &query.scope {
                SearchScope::Workspace => true,
                SearchScope::ItemType(t) => &item.item_type == t,
                SearchScope::Folder(folder_id) => {
                    item.item_type == "File"
                        && self
                            .load::<crate::FileRecord>(coll::FILES, &item.id.to_hex())?
                            .map(|f| f.folder_id == Some(*folder_id))
                            .unwrap_or(false)
                }
                SearchScope::Space(space_id) => self
                    .scan::<crate::SpaceItem>(coll::SPACE_ITEMS, "")?
                    .iter()
                    .any(|p| p.space_id == *space_id && p.item_id == item.id),
            };
            if in_scope {
                candidates.push(item);
            }
        }
        // Matching and ranking classes.
        struct Scored {
            item: crate::Item,
            fields: ItemFields,
            class: u8,
            snippet: Option<String>,
            matched_field: String,
        }
        let mut scored: Vec<Scored> = Vec::new();
        let all_terms: Vec<String> = parsed
            .terms
            .iter()
            .chain(parsed.fallback_terms.iter())
            .cloned()
            .collect();
        for item in &candidates {
            let fields = self.item_fields(ctx, item)?;
            let mut ok = true;
            for clause in &parsed.clauses {
                if !self.clause_matches(ctx, item, &fields, clause)? {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            for clause in &parsed.excluded_clauses {
                if self.clause_matches(ctx, item, &fields, clause)? {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            // Free-text terms: conjunction, each matching somewhere.
            let mut best_class: Option<u8> = None;
            let mut snippet: Option<String> = None;
            let mut matched_field = String::new();
            for term in &all_terms {
                let (class, field, snip) = match_text_in_fields(self, term, &fields);
                match class {
                    Some(c) => {
                        if best_class.map(|b| c < b).unwrap_or(true) {
                            best_class = Some(c);
                            matched_field = field;
                            snippet = snip;
                        }
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            for phrase in &parsed.phrases {
                let hit = [
                    (0u8, "title", fields.title.clone()),
                    (1, "property", fields.property_text.join(" ")),
                    (1, "tag", fields.tag_labels.join(" ")),
                    (2, "body", fields.body_text.join(" ")),
                    (3, "extracted", fields.extracted_text.join(" ")),
                ]
                .into_iter()
                .find(|(_, _, text)| phrase_matches_text(phrase, text));
                match hit {
                    Some((c, field, _)) => {
                        if best_class.map(|b| c < b).unwrap_or(true) {
                            best_class = Some(c);
                            matched_field = field.to_string();
                        }
                    }
                    None => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                continue;
            }
            for term in &parsed.excluded_terms {
                if match_text_in_fields(self, term, &fields).0.is_some() {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            scored.push(Scored {
                item: item.clone(),
                fields,
                class: best_class.unwrap_or(1),
                snippet,
                matched_field: if matched_field.is_empty() {
                    "clause".to_string()
                } else {
                    matched_field
                },
            });
        }
        // Facets over the filtered, matched set, before pagination.
        let facets = compute_facets(
            self,
            &scored
                .iter()
                .map(|s| (&s.item, &s.fields))
                .collect::<Vec<_>>(),
        )?;
        // Ordering.
        match query.sort {
            SearchSort::Relevance => {
                scored.sort_by(|a, b| {
                    a.class
                        .cmp(&b.class)
                        .then_with(|| b.item.updated_at.cmp(&a.item.updated_at))
                        .then_with(|| fold(&a.item.title).cmp(&fold(&b.item.title)))
                        .then_with(|| a.item.id.cmp(&b.item.id))
                });
            }
            SearchSort::ModifiedDesc => {
                scored.sort_by(|a, b| {
                    b.item
                        .updated_at
                        .cmp(&a.item.updated_at)
                        .then_with(|| fold(&a.item.title).cmp(&fold(&b.item.title)))
                        .then_with(|| a.item.id.cmp(&b.item.id))
                });
            }
            SearchSort::CreatedDesc => {
                scored.sort_by(|a, b| {
                    b.item
                        .created_at
                        .cmp(&a.item.created_at)
                        .then_with(|| fold(&a.item.title).cmp(&fold(&b.item.title)))
                        .then_with(|| a.item.id.cmp(&b.item.id))
                });
            }
        }
        let mut results: Vec<SearchResult> = scored
            .into_iter()
            .map(|s| SearchResult {
                item: s.item,
                snippet: s.snippet,
                related: false,
                matched_field: s.matched_field,
            })
            .collect();
        // One-hop expansion: linked items after direct matches,
        // labelled related, permission-filtered per hop.
        if query.include_related {
            let direct_ids: std::collections::HashSet<crate::Id> =
                results.iter().map(|r| r.item.id).collect();
            let mut related: Vec<SearchResult> = Vec::new();
            let links: Vec<crate::Link> = self.scan(coll::LINKS, "")?;
            for link in links {
                if link.workspace_id != ctx.workspace_id || link.state != crate::LinkState::Live {
                    continue;
                }
                let pair = match (&link.source, &link.target) {
                    (crate::Endpoint::Item(a), crate::Endpoint::Item(b)) => (*a, *b),
                    _ => continue,
                };
                for (from, to) in [pair, (pair.1, pair.0)] {
                    if direct_ids.contains(&from) && !direct_ids.contains(&to) {
                        if let Some(item) = self.item_by_id(to)? {
                            if !item.deleted
                                && self.access_level_for(ctx.user_id, &item)?.is_some()
                                && !related.iter().any(|r: &SearchResult| r.item.id == to)
                            {
                                related.push(SearchResult {
                                    item,
                                    snippet: None,
                                    related: true,
                                    matched_field: "related".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            results.extend(related);
        }
        // Pagination: an opaque token carrying the offset.
        let page_size = query
            .page_size
            .unwrap_or(self.config.search_page_size)
            .clamp(1, self.config.search_max_page_size);
        let offset: usize = query
            .page_token
            .as_deref()
            .and_then(|t| t.strip_prefix("o:"))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        let total = results.len();
        let page: Vec<SearchResult> = results.into_iter().skip(offset).take(page_size).collect();
        let next = if offset + page.len() < total {
            Some(format!("o:{}", offset + page.len()))
        } else {
            None
        };
        Ok(SearchResponse {
            results: page,
            facets,
            next_page_token: next,
            explanation: None,
        })
    }

    // -------------------------------------------------------- recents

    /// Record that the actor opened an item. Results and listings
    /// never add to the recent list; only opening does.
    pub fn record_open(&self, ctx: &ActorContext, item_id: crate::Id) -> DomainResult<()> {
        let _guard = self.write_guard();
        let item = self.require_item(item_id)?;
        if item.workspace_id != ctx.workspace_id
            || self.access_level_for(ctx.user_id, &item)?.is_none()
        {
            return Err(DomainError::not_found("item not found"));
        }
        self.save(
            coll::RECENT,
            &format!("{}:{}", ctx.user_id.to_hex(), item_id.to_hex()),
            &self.now(),
        )?;
        Ok(())
    }

    /// The actor's recent list, most recent first, with deleted
    /// and now-inaccessible items removed.
    pub fn recent_list(&self, ctx: &ActorContext) -> DomainResult<Vec<crate::Item>> {
        let prefix = format!("{}:", ctx.user_id.to_hex());
        let rows = self.store.scan_prefix(coll::RECENT, &prefix)?;
        let mut entries: Vec<(i64, crate::Id)> = Vec::new();
        for (key, bytes) in rows {
            let at: i64 = serde_json::from_slice(&bytes)
                .map_err(|e| DomainError::ServiceUnavailable(e.to_string()))?;
            if let Some((_, item_hex)) = key.rsplit_once(':') {
                if let Some(id) = crate::Id::parse(item_hex) {
                    entries.push((at, id));
                }
            }
        }
        entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        entries.truncate(self.config.recent_list_limit);
        let mut out = Vec::new();
        for (_, id) in entries {
            if let Some(item) = self.item_by_id(id)? {
                if !item.deleted && self.access_level_for(ctx.user_id, &item)?.is_some() {
                    out.push(item);
                }
            }
        }
        Ok(out)
    }

    // ---------------------------------------------------- command menu

    /// The command menu for the actor: commands they may run,
    /// their recent items, and addressable people, each group
    /// filtered by the typed text (prefix and substring, folded).
    pub fn command_menu(&self, ctx: &ActorContext, filter: &str) -> DomainResult<CommandMenu> {
        let commands: Vec<Command> = self
            .command_registry(ctx)?
            .into_iter()
            .filter(|c| label_matches(&c.label, filter))
            .collect();
        let recent: Vec<crate::Item> = self
            .recent_list(ctx)?
            .into_iter()
            .filter(|i| label_matches(&i.title, filter))
            .collect();
        let mut people = Vec::new();
        for membership in self.active_memberships(ctx.workspace_id)? {
            if let Some(user) = self.user_by_id(membership.user_id)? {
                if label_matches(&user.display_name, filter) {
                    people.push(CommandPerson {
                        user_id: user.id,
                        display_name: user.display_name,
                        email: user.email,
                    });
                }
            }
        }
        Ok(CommandMenu {
            commands,
            recent,
            people,
        })
    }

    fn command_registry(&self, ctx: &ActorContext) -> DomainResult<Vec<Command>> {
        let policy = self.policy(ctx.workspace_id)?;
        let is_admin = ctx.role != crate::Role::Member;
        let mut commands = vec![
            Command {
                id: "create-task".to_string(),
                label: "Create a Task".to_string(),
                enabled: true,
            },
            Command {
                id: "create-document".to_string(),
                label: "Create a Document".to_string(),
                enabled: true,
            },
            Command {
                id: "upload-file".to_string(),
                label: "Upload a File".to_string(),
                enabled: true,
            },
        ];
        if is_admin || policy.members_can_invite {
            commands.push(Command {
                id: "invite-member".to_string(),
                label: "Invite a Member".to_string(),
                enabled: true,
            });
        }
        if is_admin {
            commands.push(Command {
                id: "workspace-settings".to_string(),
                label: "Workspace Settings".to_string(),
                enabled: true,
            });
            commands.push(Command {
                id: "administration".to_string(),
                label: "Administration".to_string(),
                enabled: true,
            });
        }
        Ok(commands)
    }

    /// Execute a command from the menu. Standing is re-checked at
    /// execution time, never trusted from the menu's display.
    pub fn execute_command(
        &self,
        ctx: &ActorContext,
        command_id: &str,
    ) -> DomainResult<CommandOutcome> {
        let registry = self.command_registry(ctx)?;
        if !registry.iter().any(|c| c.id == command_id && c.enabled) {
            return Err(DomainError::unauthorised(
                "command is not available to this actor",
            ));
        }
        match command_id {
            "create-task" => {
                let item = self.create_item(ctx, "Task", "Untitled Task")?;
                Ok(CommandOutcome::CreatedItem(item))
            }
            "create-document" => {
                let item = self.create_item(ctx, "Document", "Untitled Document")?;
                Ok(CommandOutcome::CreatedItem(item))
            }
            "upload-file" | "invite-member" | "workspace-settings" | "administration" => {
                Ok(CommandOutcome::RequiresInput(command_id.to_string()))
            }
            _ => Err(DomainError::not_found("unknown command")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct CommandPerson {
    pub user_id: crate::Id,
    pub display_name: String,
    pub email: String,
}

#[derive(Debug, Clone)]
pub struct CommandMenu {
    pub commands: Vec<Command>,
    pub recent: Vec<crate::Item>,
    pub people: Vec<CommandPerson>,
}

#[derive(Debug, Clone)]
pub enum CommandOutcome {
    CreatedItem(crate::Item),
    /// The command needs further input from its own surface
    /// (a file picker, an address, a settings form).
    RequiresInput(String),
}

fn label_matches(label: &str, filter: &str) -> bool {
    let filter = fold(filter.trim());
    if filter.is_empty() {
        return true;
    }
    let label = fold(label);
    label.split_whitespace().any(|w| w.starts_with(&filter)) || label.contains(&filter)
}

#[derive(Debug, Clone)]
struct ItemFields {
    title: String,
    property_text: Vec<String>,
    body_text: Vec<String>,
    extracted_text: Vec<String>,
    linked_labels: Vec<String>,
    choice_labels: Vec<String>,
    person_ids: Vec<crate::Id>,
    due_dates: Vec<String>,
    tag_labels: Vec<String>,
}

/// Match one free-text term across the fields, returning the best
/// (lowest) rank class, the field name, and a snippet.
fn match_text_in_fields<S: Store>(
    domain: &Domain<S>,
    term: &str,
    fields: &ItemFields,
) -> (Option<u8>, String, Option<String>) {
    if term_matches_text(term, &fields.title) {
        return (Some(0), "title".to_string(), None);
    }
    for label in fields.choice_labels.iter().chain(fields.tag_labels.iter()) {
        if term_matches_text(term, label) {
            return (Some(1), "property".to_string(), None);
        }
    }
    for text in &fields.property_text {
        if term_matches_text(term, text) {
            return (
                Some(1),
                "property".to_string(),
                snippet_around(text, term, domain.config.snippet_bound),
            );
        }
    }
    for text in &fields.body_text {
        if term_matches_text(term, text) {
            return (
                Some(2),
                "body".to_string(),
                snippet_around(text, term, domain.config.snippet_bound),
            );
        }
    }
    for text in &fields.extracted_text {
        if term_matches_text(term, text) {
            return (
                Some(3),
                "extracted".to_string(),
                snippet_around(text, term, domain.config.snippet_bound),
            );
        }
    }
    for label in &fields.linked_labels {
        if term_matches_text(term, label) {
            return (Some(4), "related".to_string(), None);
        }
    }
    (None, String::new(), None)
}

fn compute_facets<S: Store>(
    domain: &Domain<S>,
    entries: &[(&crate::Item, &ItemFields)],
) -> DomainResult<Vec<Facet>> {
    let _ = domain;
    let mut types: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut tags: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut creators: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (item, fields) in entries {
        *types.entry(item.item_type.clone()).or_default() += 1;
        for tag in &fields.tag_labels {
            *tags.entry(tag.clone()).or_default() += 1;
        }
        *creators.entry(item.owner_id.to_hex()).or_default() += 1;
    }
    let to_values = |map: std::collections::BTreeMap<String, usize>| {
        map.into_iter().collect::<Vec<(String, usize)>>()
    };
    Ok(vec![
        Facet {
            name: "type".to_string(),
            values: to_values(types),
        },
        Facet {
            name: "tag".to_string(),
            values: to_values(tags),
        },
        Facet {
            name: "creator".to_string(),
            values: to_values(creators),
        },
    ])
}

fn compare_date(value: &str, operator: &str, target: &str) -> bool {
    // ISO calendar dates compare correctly as strings.
    match operator {
        "<" => value < target,
        ">" => value > target,
        _ => value == target,
    }
}

fn date_day_start(date: &str) -> i64 {
    // Days from civil date (Howard Hinnant's algorithm), times the
    // day length in milliseconds.
    let y: i64 = date[0..4].parse().unwrap_or(1970);
    let m: i64 = date[5..7].parse().unwrap_or(1);
    let d: i64 = date[8..10].parse().unwrap_or(1);
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) * 86_400_000
}

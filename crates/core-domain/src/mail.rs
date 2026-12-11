//! WP15 — Mail (specification pass S10) on the WP14 sync
//! foundations.
//!
//! A Mail Account is a WP14 mail connection. The Mail Thread is
//! an Item; its messages are ordered by sent time, then provider
//! order. Backfill is complete-history: a partial mirror says so
//! wherever the thread list is read. Folders mirror the provider
//! under External Authority — local triage never writes a folder,
//! and a provider folder move is applied as provider truth.
//!
//! Sending respects the exact ceilings established in
//! observation: a send request over 2,097,152 bytes is refused,
//! and combined declared attachment bytes over 18,000,000 are
//! refused at reservation. Where the reference product silently
//! dropped oversized sends, this product surfaces the failure
//! with the Draft preserved (ledger entry 129 — a deliberate,
//! recorded divergence).
//!
//! Shared Inboxes are collective for both Triage State and Seen
//! (entry 131): one handler's handling is every handler's state,
//! with the handling member recorded per action.

use crate::coll;
use crate::inbox::MailSignals;
use crate::syncprov::{ProviderChange, ProviderConnection, ProviderKind};
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::{BlobStore, Store};
use serde::{Deserialize, Serialize};

/// The send-request ceiling, in bytes (observed exactly).
pub const SEND_REQUEST_CEILING: u64 = 2_097_152;
/// The combined attachment ceiling at reservation, in bytes
/// (observed exactly).
pub const ATTACHMENT_CEILING: u64 = 18_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum MessageDirection {
    Inbound,
    Outbound,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailThreadRec {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub connection_id: crate::Id,
    pub provider_thread_id: String,
    pub subject: String,
    pub folder: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub last_activity_at: i64,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub shared_inbox_id: Option<crate::Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailMessageRec {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub thread_item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    pub provider_message_id: String,
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub sent_at: i64,
    /// Provider order within the thread (application order as the
    /// tie-break after sent time).
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub order: u64,
    pub direction: MessageDirection,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailThreadView {
    pub thread: MailThreadRec,
    /// True while any stream of the thread's connection has not
    /// completed backfill: results from this account are partial
    /// and the surface must say so (S08 test 5).
    pub sync_partial: bool,
    pub source_disconnected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct AttachmentReservation {
    pub name: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub declared_size: u64,
    pub fingerprint: String,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub file_id: Option<crate::Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(
        export,
        export_to = "../../../apps/ui/src/api-types.ts",
        rename_all = "snake_case"
    )
)]
pub enum DraftState {
    Draft,
    Sent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct MailDraft {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub connection_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub author_user_id: crate::Id,
    pub author_is_agent: bool,
    /// For agent-authored drafts: the member who asked. The draft
    /// is visible to that member and to no one else until sent.
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub requesting_member_id: Option<crate::Id>,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub approved_by: Option<crate::Id>,
    #[cfg_attr(feature = "ts", ts(type = "string | null"))]
    pub thread_item_id: Option<crate::Id>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
    pub attachments: Vec<AttachmentReservation>,
    pub state: DraftState,
    pub last_send_error: Option<String>,
    /// An earlier submission's outcome is unresolved: sending is
    /// blocked until it is reconciled (never silently retried).
    pub send_blocked: bool,
    /// Submission attempts so far. A provider rejection closes
    /// one submission; the retry is a NEW submission under a
    /// fresh idempotency key (the ledger's recorded outcome for
    /// the old key stands).
    #[serde(default)]
    pub send_attempts: u32,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedInbox {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub connection_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string[]"))]
    pub handler_user_ids: Vec<crate::Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(export, export_to = "../../../apps/ui/src/api-types.ts")
)]
pub struct SharedThreadState {
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub thread_item_id: crate::Id,
    #[cfg_attr(feature = "ts", ts(type = "string"))]
    pub workspace_id: crate::Id,
    pub triage: crate::TriageState,
    pub seen: crate::SeenState,
    /// (handler, action, at) per handling action.
    #[cfg_attr(feature = "ts", ts(type = "[string, string, number][]"))]
    pub handling: Vec<(crate::Id, String, i64)>,
}

fn strings(payload: &serde_json::Value, key: &str) -> Vec<String> {
    payload
        .get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn str_field(payload: &serde_json::Value, key: &str) -> String {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Deterministic content signals for the automatic classification
/// layer (entry 130). Keyword and header based; no provider
/// importance marking is read.
pub fn mail_signals(
    payload: &serde_json::Value,
    body: &str,
    subject: &str,
    from: &str,
) -> MailSignals {
    let lower_subject = subject.to_lowercase();
    let lower_body = body.to_lowercase();
    let lower_from = from.to_lowercase();
    let headers = payload
        .get("headers")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let header_bool = |key: &str| headers.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let contains_any = |needles: &[&str]| {
        needles
            .iter()
            .any(|n| lower_subject.contains(n) || lower_body.contains(n))
    };
    let list_machinery = header_bool("list_unsubscribe") || header_bool("list_id");
    let bulk = header_bool("bulk") || header_bool("precedence_bulk") || list_machinery;
    let newsletter = list_machinery || contains_any(&["newsletter"]);
    let receipt = contains_any(&["receipt", "invoice", "your order", "payment received"]);
    let promotion = contains_any(&[
        "% off",
        "sale ends",
        "promotion",
        "special offer",
        "discount",
    ]);
    let automated = bulk
        || lower_from.contains("noreply")
        || lower_from.contains("no-reply")
        || lower_from.contains("mailer-daemon")
        || lower_from.contains("notifications@")
        || lower_from.contains("notification@");
    let low_priority_automated = contains_any(&[
        "has shipped",
        "out for delivery",
        "delivery update",
        "your statement",
        "weekly digest",
        "daily digest",
        "calendar notification",
        "system notification",
    ]) || lower_from.contains("notifications");
    let directed = contains_any(&[
        "please review",
        "can you",
        "could you",
        "action required",
        "your approval",
        "please confirm",
        "let me know",
    ]) || lower_body.contains('?');
    MailSignals {
        bulk,
        newsletter,
        receipt,
        promotion,
        automated,
        low_priority_automated,
        directed,
        human_reply: false,
    }
}

impl<S: Store + BlobStore> Domain<S> {
    fn mail_thread_by_provider(
        &self,
        connection_id: crate::Id,
        provider_thread_id: &str,
    ) -> DomainResult<Option<MailThreadRec>> {
        Ok(self
            .scan::<MailThreadRec>(coll::MAIL_THREADS, "")?
            .into_iter()
            .find(|t| {
                t.connection_id == connection_id && t.provider_thread_id == provider_thread_id
            }))
    }

    fn save_mail_thread(&self, thread: &MailThreadRec) -> DomainResult<()> {
        self.save(coll::MAIL_THREADS, &thread.item_id.to_hex(), thread)
    }

    pub fn mail_thread(&self, thread_item_id: crate::Id) -> DomainResult<Option<MailThreadRec>> {
        self.load(coll::MAIL_THREADS, &thread_item_id.to_hex())
    }

    pub fn thread_messages(&self, thread_item_id: crate::Id) -> DomainResult<Vec<MailMessageRec>> {
        let mut out: Vec<MailMessageRec> = self
            .scan::<MailMessageRec>(coll::MAIL_MESSAGES, "")?
            .into_iter()
            .filter(|m| m.thread_item_id == thread_item_id)
            .collect();
        out.sort_by(|a, b| a.sent_at.cmp(&b.sent_at).then(a.order.cmp(&b.order)));
        Ok(out)
    }

    /// Apply one mail change from a provider (WP14 dispatch).
    /// Idempotent per (connection, provider message identity): a
    /// re-delivered message updates folder truth and nothing else.
    pub fn ingest_mail_change(
        &self,
        ctx: &ActorContext,
        connection: &ProviderConnection,
        change: &ProviderChange,
    ) -> DomainResult<()> {
        let payload = &change.payload;
        if payload
            .get("parse_error")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            // Counted and reported to the owner; never blocks the
            // rest of the sync (S10 test 10).
            self.note_parse_failure(connection.id)?;
            return Ok(());
        }
        let provider_thread_id = str_field(payload, "thread_id");
        let provider_message_id = if change.external_id.is_empty() {
            str_field(payload, "message_id")
        } else {
            change.external_id.clone()
        };
        let subject = str_field(payload, "subject");
        let folder = {
            let f = str_field(payload, "folder");
            if f.is_empty() {
                "Inbox".to_string()
            } else {
                f
            }
        };
        let mut thread = match self.mail_thread_by_provider(connection.id, &provider_thread_id)? {
            Some(thread) => thread,
            None => {
                let item = self.create_item(ctx, "MailThread", &subject)?;
                let thread = MailThreadRec {
                    item_id: item.id,
                    workspace_id: ctx.workspace_id,
                    connection_id: connection.id,
                    provider_thread_id: provider_thread_id.clone(),
                    subject: subject.clone(),
                    folder: folder.clone(),
                    last_activity_at: 0,
                    shared_inbox_id: self
                        .shared_inbox_for_connection(connection.id)?
                        .map(|inbox| inbox.id),
                };
                self.save_mail_thread(&thread)?;
                if let Some(inbox) = self.shared_inbox_for_connection(connection.id)? {
                    for handler in &inbox.handler_user_ids {
                        if *handler != ctx.user_id {
                            let _ = self.grant_access(
                                ctx,
                                thread.item_id,
                                *handler,
                                crate::AccessLevel::Viewer,
                            );
                        }
                    }
                }
                thread
            }
        };
        // Idempotency / folder truth.
        let existing = self
            .scan::<MailMessageRec>(coll::MAIL_MESSAGES, "")?
            .into_iter()
            .find(|m| {
                m.thread_item_id == thread.item_id && m.provider_message_id == provider_message_id
            });
        if let Some(mut message) = existing {
            if message.folder != folder {
                message.folder = folder.clone();
                self.save(coll::MAIL_MESSAGES, &message.id.to_hex(), &message)?;
                thread.folder = folder;
                self.save_mail_thread(&thread)?;
            }
            return Ok(());
        }
        let sent_at = payload.get("sent_at").and_then(|v| v.as_i64()).unwrap_or(0);
        let direction = match str_field(payload, "direction").as_str() {
            "outbound" => MessageDirection::Outbound,
            _ => MessageDirection::Inbound,
        };
        let order = self.thread_messages(thread.item_id)?.len() as u64;
        let message = MailMessageRec {
            id: self.new_id(),
            thread_item_id: thread.item_id,
            workspace_id: ctx.workspace_id,
            provider_message_id,
            from: str_field(payload, "from"),
            to: strings(payload, "to"),
            cc: strings(payload, "cc"),
            bcc: strings(payload, "bcc"),
            subject: subject.clone(),
            body: str_field(payload, "body"),
            sent_at,
            order,
            direction,
            folder: folder.clone(),
        };
        self.save(coll::MAIL_MESSAGES, &message.id.to_hex(), &message)?;
        // Attachments ingest through the file pipeline, in
        // position order, with the mail origin.
        if let Some(attachments) = payload.get("attachments").and_then(|v| v.as_array()) {
            for (position, attachment) in attachments.iter().enumerate() {
                let data = str_field(attachment, "data");
                let _ = self.ingest_attachment(
                    ctx,
                    thread.item_id,
                    position as u32,
                    &str_field(attachment, "name"),
                    &str_field(attachment, "content_type"),
                    data.as_bytes(),
                    crate::FileOrigin::MailAttachment,
                )?;
            }
        }
        if sent_at > thread.last_activity_at {
            thread.last_activity_at = sent_at;
        }
        thread.folder = folder;
        self.save_mail_thread(&thread)?;
        if direction == MessageDirection::Inbound {
            // Inbox entries: handlers for a shared inbox, else the
            // account owner. Classification: rules first, then the
            // automatic layer under each member's own sensitivity.
            let mut signals = mail_signals(payload, &message.body, &message.subject, &message.from);
            if message.subject.starts_with("Re:") {
                let has_outbound = self
                    .thread_messages(thread.item_id)?
                    .iter()
                    .any(|m| m.direction == MessageDirection::Outbound);
                signals.human_reply = has_outbound;
            }
            let recipients: Vec<crate::Id> =
                match self.shared_inbox_for_connection(connection.id)? {
                    Some(inbox) => inbox.handler_user_ids.clone(),
                    None => vec![ctx.user_id],
                };
            let seq = self.emit(
                ctx.workspace_id,
                "mail.received",
                Some(ctx.user_id),
                serde_json::json!({ "thread_id": thread.item_id.to_hex() }),
            )?;
            for member_id in recipients {
                let classification = self
                    .classify_mail_for(ctx.workspace_id, member_id, &message.from, &signals)
                    .unwrap_or(crate::Classification::Signal);
                self.raise_mail_entry(
                    ctx.workspace_id,
                    member_id,
                    thread.item_id,
                    crate::InboxReason::MailReceived,
                    &message.from,
                    seq,
                    classification,
                )?;
            }
            // CRM automatic association (WP17); a failure here is
            // recorded on the association surface, never fatal to
            // mail.
            let _ = self.crm_auto_associate_mail(ctx, &thread, &message);
        }
        Ok(())
    }

    /// Threads the member can open, across their accounts or one
    /// account, newest activity first. Partial sync is reported,
    /// never hidden.
    pub fn list_mail_threads(
        &self,
        ctx: &ActorContext,
        connection_id: Option<crate::Id>,
    ) -> DomainResult<Vec<MailThreadView>> {
        let mut out = Vec::new();
        for thread in self.scan::<MailThreadRec>(coll::MAIL_THREADS, "")? {
            if thread.workspace_id != ctx.workspace_id {
                continue;
            }
            if let Some(filter) = connection_id {
                if thread.connection_id != filter {
                    continue;
                }
            }
            let item = match self.item_by_id(thread.item_id)? {
                Some(item) if !item.deleted => item,
                _ => continue,
            };
            if self.access_level_for(ctx.user_id, &item)?.is_none() {
                continue;
            }
            let connection = self.provider_connection(thread.connection_id)?;
            let sync_partial = match &connection {
                Some(connection) => self
                    .connection_streams(connection.id)?
                    .iter()
                    .any(|s| !s.backfill_complete),
                None => false,
            };
            out.push(MailThreadView {
                source_disconnected: connection
                    .as_ref()
                    .map(|c| c.source_disconnected)
                    .unwrap_or(false),
                thread,
                sync_partial,
            });
        }
        out.sort_by_key(|view| std::cmp::Reverse(view.thread.last_activity_at));
        Ok(out)
    }

    /// Read a thread: the thread and its messages in sent order.
    /// Not-found for a member who cannot open it.
    pub fn read_mail_thread(
        &self,
        ctx: &ActorContext,
        thread_item_id: crate::Id,
    ) -> DomainResult<(MailThreadRec, Vec<MailMessageRec>)> {
        let thread = self
            .mail_thread(thread_item_id)?
            .ok_or_else(|| DomainError::not_found("mail thread not found"))?;
        self.require_level(ctx, thread_item_id, crate::AccessLevel::Viewer)?;
        Ok((thread, self.thread_messages(thread_item_id)?))
    }

    /// Share a thread into a Conversation Space: space members can
    /// open the thread including later replies; sending from the
    /// owner's mailbox stays the owner's (connection management is
    /// unchanged).
    pub fn share_thread_to_space(
        &self,
        ctx: &ActorContext,
        thread_item_id: crate::Id,
        space_id: crate::Id,
    ) -> DomainResult<crate::Link> {
        self.require_level(ctx, thread_item_id, crate::AccessLevel::Editor)?;
        self.link_item_into_space(ctx, space_id, thread_item_id, crate::AccessLevel::Viewer)
    }

    /// Task from thread: the task carries the Origin Link; the
    /// thread's own triage is untouched by the task's life.
    pub fn create_task_from_thread(
        &self,
        ctx: &ActorContext,
        thread_item_id: crate::Id,
        title: &str,
    ) -> DomainResult<crate::tasks::Task> {
        self.require_level(ctx, thread_item_id, crate::AccessLevel::Viewer)?;
        self.create_task(
            ctx,
            crate::tasks::CreateTask {
                title: title.to_string(),
                origin: Some(crate::tasks::OriginLink {
                    kind: crate::tasks::OriginKind::MailThread,
                    target_item_id: Some(thread_item_id),
                }),
                team_context: true,
                ..Default::default()
            },
        )
    }

    // ------------------------------------------------------------- drafts

    fn save_draft(&self, draft: &MailDraft) -> DomainResult<()> {
        self.save(coll::MAIL_DRAFTS, &draft.id.to_hex(), draft)
    }

    pub fn mail_draft(&self, draft_id: crate::Id) -> DomainResult<Option<MailDraft>> {
        self.load(coll::MAIL_DRAFTS, &draft_id.to_hex())
    }

    fn draft_visible_to(&self, draft: &MailDraft, user_id: crate::Id) -> bool {
        draft.author_user_id == user_id
            || draft.requesting_member_id == Some(user_id)
            || draft.approved_by == Some(user_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_draft(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        thread_item_id: Option<crate::Id>,
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        subject: &str,
        body: &str,
    ) -> DomainResult<MailDraft> {
        self.create_draft_inner(
            ctx,
            connection_id,
            thread_item_id,
            to,
            cc,
            bcc,
            subject,
            body,
            false,
            None,
        )
    }

    /// An agent-authored draft (authorship lands here; execution
    /// is M4): visible only to the requesting member, and it
    /// cannot be sent until a member approves it.
    pub fn create_agent_draft(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        thread_item_id: Option<crate::Id>,
        to: Vec<String>,
        subject: &str,
        body: &str,
    ) -> DomainResult<MailDraft> {
        self.create_draft_inner(
            ctx,
            connection_id,
            thread_item_id,
            to,
            Vec::new(),
            Vec::new(),
            subject,
            body,
            true,
            Some(ctx.user_id),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_draft_inner(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        thread_item_id: Option<crate::Id>,
        to: Vec<String>,
        cc: Vec<String>,
        bcc: Vec<String>,
        subject: &str,
        body: &str,
        author_is_agent: bool,
        requesting_member_id: Option<crate::Id>,
    ) -> DomainResult<MailDraft> {
        let connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("mail account not found"))?;
        if connection.kind != ProviderKind::Mail {
            return Err(DomainError::validation("the account is not a mail account"));
        }
        let item = self.create_item(ctx, "MailDraft", subject)?;
        let draft = MailDraft {
            id: self.new_id(),
            item_id: item.id,
            workspace_id: ctx.workspace_id,
            connection_id,
            author_user_id: ctx.user_id,
            author_is_agent,
            requesting_member_id,
            approved_by: None,
            thread_item_id,
            to,
            cc,
            bcc,
            subject: subject.to_string(),
            body: body.to_string(),
            attachments: Vec::new(),
            state: DraftState::Draft,
            last_send_error: None,
            send_blocked: false,
            send_attempts: 0,
            created_at: self.now(),
        };
        self.save_draft(&draft)?;
        Ok(draft)
    }

    /// Reply-all recipient computation (S10 test 16): the original
    /// recipients carry over minus the author; BCC recipients are
    /// never re-added, except the author's own address when the
    /// author was a BCC recipient of the original.
    pub fn reply_all_recipients(
        author_address: &str,
        original: &MailMessageRec,
    ) -> (Vec<String>, Vec<String>, Vec<String>) {
        let author = author_address.to_lowercase();
        let mut to: Vec<String> = Vec::new();
        for address in std::iter::once(&original.from).chain(original.to.iter()) {
            if address.to_lowercase() != author && !to.contains(address) {
                to.push(address.clone());
            }
        }
        let mut cc: Vec<String> = Vec::new();
        for address in original.cc.iter() {
            if address.to_lowercase() != author && !cc.contains(address) {
                cc.push(address.clone());
            }
        }
        let mut bcc: Vec<String> = Vec::new();
        if original.bcc.iter().any(|a| a.to_lowercase() == author) {
            bcc.push(author_address.to_string());
        }
        (to, cc, bcc)
    }

    pub fn list_drafts(&self, ctx: &ActorContext) -> DomainResult<Vec<MailDraft>> {
        let mut out: Vec<MailDraft> = self
            .scan::<MailDraft>(coll::MAIL_DRAFTS, "")?
            .into_iter()
            .filter(|d| {
                d.workspace_id == ctx.workspace_id
                    && d.state == DraftState::Draft
                    && self.draft_visible_to(d, ctx.user_id)
            })
            .collect();
        out.sort_by_key(|d| d.created_at);
        Ok(out)
    }

    pub fn approve_draft(
        &self,
        ctx: &ActorContext,
        draft_id: crate::Id,
    ) -> DomainResult<MailDraft> {
        let _guard = self.write_guard();
        let mut draft = self
            .mail_draft(draft_id)?
            .ok_or_else(|| DomainError::not_found("draft not found"))?;
        if !draft.author_is_agent {
            return Err(DomainError::validation(
                "only agent-authored drafts need approval",
            ));
        }
        if draft.requesting_member_id != Some(ctx.user_id) {
            return Err(DomainError::unauthorised(
                "the requesting member approves the draft",
            ));
        }
        draft.approved_by = Some(ctx.user_id);
        self.save_draft(&draft)?;
        Ok(draft)
    }

    /// Reserve attachment capacity on a draft. The combined
    /// declared size is checked at reservation: over the
    /// 18,000,000-byte ceiling the reservation is refused, and a
    /// zero-byte attachment is refused outright.
    pub fn reserve_draft_attachment(
        &self,
        ctx: &ActorContext,
        draft_id: crate::Id,
        name: &str,
        declared_size: u64,
        fingerprint: &str,
    ) -> DomainResult<MailDraft> {
        let _guard = self.write_guard();
        let mut draft = self
            .mail_draft(draft_id)?
            .ok_or_else(|| DomainError::not_found("draft not found"))?;
        if !self.draft_visible_to(&draft, ctx.user_id) {
            return Err(DomainError::not_found("draft not found"));
        }
        if declared_size == 0 {
            return Err(DomainError::validation(
                "a zero-byte attachment cannot be reserved",
            ));
        }
        let combined: u64 = draft.attachments.iter().map(|a| a.declared_size).sum();
        if combined + declared_size > ATTACHMENT_CEILING {
            return Err(DomainError::validation(format!(
                "combined attachment size {} exceeds the {ATTACHMENT_CEILING}-byte ceiling",
                combined + declared_size
            )));
        }
        draft.attachments.push(AttachmentReservation {
            name: name.to_string(),
            declared_size,
            fingerprint: fingerprint.to_string(),
            file_id: None,
        });
        self.save_draft(&draft)?;
        Ok(draft)
    }

    /// Complete a reservation with the actual bytes: the bytes are
    /// verified against the declared size and fingerprint; a
    /// mismatch discards the staged data and fills nothing.
    pub fn complete_draft_attachment(
        &self,
        ctx: &ActorContext,
        draft_id: crate::Id,
        index: usize,
        bytes: &[u8],
    ) -> DomainResult<MailDraft> {
        let mut draft = self
            .mail_draft(draft_id)?
            .ok_or_else(|| DomainError::not_found("draft not found"))?;
        if !self.draft_visible_to(&draft, ctx.user_id) {
            return Err(DomainError::not_found("draft not found"));
        }
        let reservation = draft
            .attachments
            .get(index)
            .cloned()
            .ok_or_else(|| DomainError::not_found("attachment reservation not found"))?;
        if bytes.len() as u64 != reservation.declared_size
            || crate::foundation::sha256_hex(bytes) != reservation.fingerprint
        {
            return Err(DomainError::validation(
                "attachment bytes do not match the reservation's declared size and fingerprint; staged data discarded",
            ));
        }
        let file = self.upload_file(
            ctx,
            &reservation.name,
            None,
            "application/octet-stream",
            bytes,
        )?;
        draft.attachments[index].file_id = Some(file.item_id);
        self.save_draft(&draft)?;
        Ok(draft)
    }

    /// The send request's byte size: subject, body, recipient
    /// headers, attachment bytes, and a fixed envelope allowance.
    fn draft_request_size(&self, draft: &MailDraft) -> u64 {
        let mut size = 512u64;
        size += draft.subject.len() as u64 + draft.body.len() as u64;
        for address in draft
            .to
            .iter()
            .chain(draft.cc.iter())
            .chain(draft.bcc.iter())
        {
            size += address.len() as u64 + 4;
        }
        for attachment in &draft.attachments {
            size += attachment.declared_size;
        }
        size
    }

    /// Send a draft. Every failure is surfaced with the draft
    /// preserved (entry 129): a malformed recipient is refused
    /// with the field named; an oversized request is refused
    /// before submission; a provider rejection leaves the draft
    /// retryable; an unresolved outcome blocks re-submission.
    /// Concurrent sends of one draft produce exactly one sent
    /// message: the submission ledger's idempotency key is the
    /// draft itself.
    pub fn send_draft(
        &self,
        ctx: &ActorContext,
        draft_id: crate::Id,
        port: &dyn crate::syncprov::ProviderPort,
    ) -> DomainResult<MailMessageRec> {
        let draft = self
            .mail_draft(draft_id)?
            .ok_or_else(|| DomainError::not_found("draft not found"))?;
        if !self.draft_visible_to(&draft, ctx.user_id) {
            return Err(DomainError::not_found("draft not found"));
        }
        if draft.state == DraftState::Sent {
            // Exactly one sent message: a repeat send returns the
            // recorded message rather than sending again.
            let sent = self
                .scan::<MailMessageRec>(coll::MAIL_MESSAGES, "")?
                .into_iter()
                .find(|m| {
                    m.provider_message_id
                        .starts_with(&format!("draft:{}:", draft.id.to_hex()))
                });
            return match sent {
                Some(message) => Ok(message),
                None => Err(DomainError::conflict("the draft is already sent")),
            };
        }
        if draft.send_blocked {
            return Err(DomainError::conflict(
                "a previous submission's outcome is unresolved; reconcile it before re-submitting",
            ));
        }
        if draft.author_is_agent && draft.approved_by.is_none() {
            return Err(DomainError::unauthorised(
                "an agent-authored draft needs a member's approval before it can be sent",
            ));
        }
        // Recipient validation names the field (test 11).
        for (field, addresses) in [("to", &draft.to), ("cc", &draft.cc), ("bcc", &draft.bcc)] {
            for address in addresses {
                if crate::foundation::validate_email(address).is_err() {
                    let mut draft = draft.clone();
                    draft.last_send_error =
                        Some(format!("invalid recipient in field '{field}': {address}"));
                    self.save_draft(&draft)?;
                    return Err(DomainError::validation(format!(
                        "invalid recipient in field '{field}': {address}"
                    )));
                }
            }
        }
        if draft.to.is_empty() {
            return Err(DomainError::validation(
                "a draft needs at least one recipient",
            ));
        }
        // The request ceiling is enforced before submission, and
        // the refusal is surfaced (entry 129).
        let size = self.draft_request_size(&draft);
        if size > SEND_REQUEST_CEILING {
            let mut draft = draft.clone();
            draft.last_send_error = Some(format!(
                "send request of {size} bytes exceeds the {SEND_REQUEST_CEILING}-byte ceiling"
            ));
            self.save_draft(&draft)?;
            return Err(DomainError::validation(format!(
                "send request of {size} bytes exceeds the {SEND_REQUEST_CEILING}-byte ceiling"
            )));
        }
        let payload = serde_json::json!({
            "to": draft.to, "cc": draft.cc, "bcc": draft.bcc,
            "subject": draft.subject, "body": draft.body,
            "thread_id": draft.thread_item_id.map(|id| id.to_hex()),
        });
        let key = format!("draft:{}:{}", draft.id.to_hex(), draft.send_attempts);
        let action =
            self.submit_outbound(ctx, draft.connection_id, "mail.send", &key, &payload, port);
        let action = match action {
            Ok(action) => action,
            Err(error) => {
                let mut draft = draft.clone();
                draft.send_blocked = true;
                draft.last_send_error = Some(error.message().to_string());
                self.save_draft(&draft)?;
                return Err(error);
            }
        };
        match action.state {
            crate::syncprov::OutboundState::Accepted => {
                let thread_item_id = match draft.thread_item_id {
                    Some(id) => id,
                    None => {
                        let connection = self
                            .provider_connection(draft.connection_id)?
                            .ok_or_else(|| DomainError::not_found("mail account not found"))?;
                        let item = self.create_item(ctx, "MailThread", &draft.subject)?;
                        let thread = MailThreadRec {
                            item_id: item.id,
                            workspace_id: ctx.workspace_id,
                            connection_id: draft.connection_id,
                            provider_thread_id: action
                                .external_id
                                .clone()
                                .unwrap_or_else(|| format!("local:{}", draft.id.to_hex())),
                            subject: draft.subject.clone(),
                            folder: "Sent".to_string(),
                            last_activity_at: self.now(),
                            shared_inbox_id: self
                                .shared_inbox_for_connection(connection.id)?
                                .map(|inbox| inbox.id),
                        };
                        self.save_mail_thread(&thread)?;
                        item.id
                    }
                };
                let order = self.thread_messages(thread_item_id)?.len() as u64;
                let message = MailMessageRec {
                    id: self.new_id(),
                    thread_item_id,
                    workspace_id: ctx.workspace_id,
                    provider_message_id: key.clone(),
                    from: self
                        .provider_connection(draft.connection_id)?
                        .map(|c| c.external_account)
                        .unwrap_or_default(),
                    to: draft.to.clone(),
                    cc: draft.cc.clone(),
                    bcc: draft.bcc.clone(),
                    subject: draft.subject.clone(),
                    body: draft.body.clone(),
                    sent_at: self.now(),
                    order,
                    direction: MessageDirection::Outbound,
                    folder: "Sent".to_string(),
                };
                self.save(coll::MAIL_MESSAGES, &message.id.to_hex(), &message)?;
                let mut draft = draft.clone();
                draft.state = DraftState::Sent;
                draft.last_send_error = None;
                self.save_draft(&draft)?;
                Ok(message)
            }
            crate::syncprov::OutboundState::Rejected => {
                let reason = action
                    .detail
                    .clone()
                    .unwrap_or_else(|| "the provider rejected the send".to_string());
                let mut draft = draft.clone();
                draft.last_send_error = Some(reason.clone());
                draft.send_attempts += 1;
                self.save_draft(&draft)?;
                Err(DomainError::Unprocessable(reason))
            }
            crate::syncprov::OutboundState::Unknown | crate::syncprov::OutboundState::Submitted => {
                let reason = action
                    .detail
                    .clone()
                    .unwrap_or_else(|| "the send's outcome is unresolved".to_string());
                let mut draft = draft.clone();
                draft.send_blocked = true;
                draft.last_send_error = Some(reason.clone());
                self.save_draft(&draft)?;
                Err(DomainError::conflict(reason))
            }
        }
    }

    // ------------------------------------------------------- shared inboxes

    pub fn shared_inbox_for_connection(
        &self,
        connection_id: crate::Id,
    ) -> DomainResult<Option<SharedInbox>> {
        Ok(self
            .scan::<SharedInbox>(coll::SHARED_INBOXES, "")?
            .into_iter()
            .find(|i| i.connection_id == connection_id))
    }

    /// Register (or extend) the shared inbox on a mail connection:
    /// the named members become handlers, with read access to the
    /// connection's threads and collective triage over them.
    pub fn register_shared_inbox(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        handler_user_ids: Vec<crate::Id>,
    ) -> DomainResult<SharedInbox> {
        let connection = self
            .provider_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("mail account not found"))?;
        if connection.kind != ProviderKind::Mail {
            return Err(DomainError::validation(
                "a shared inbox belongs to a mail account",
            ));
        }
        let inbox = match self.shared_inbox_for_connection(connection_id)? {
            Some(mut inbox) => {
                for handler in &handler_user_ids {
                    if !inbox.handler_user_ids.contains(handler) {
                        inbox.handler_user_ids.push(*handler);
                    }
                }
                inbox
            }
            None => SharedInbox {
                id: self.new_id(),
                workspace_id: ctx.workspace_id,
                connection_id,
                handler_user_ids: handler_user_ids.clone(),
            },
        };
        self.save(coll::SHARED_INBOXES, &inbox.id.to_hex(), &inbox)?;
        // Existing threads join the inbox and open to handlers.
        let threads: Vec<MailThreadRec> = self
            .scan::<MailThreadRec>(coll::MAIL_THREADS, "")?
            .into_iter()
            .filter(|t| t.connection_id == connection_id)
            .collect();
        for mut thread in threads {
            thread.shared_inbox_id = Some(inbox.id);
            self.save_mail_thread(&thread)?;
            for handler in &handler_user_ids {
                if *handler != ctx.user_id {
                    let _ = self.grant_access(
                        ctx,
                        thread.item_id,
                        *handler,
                        crate::AccessLevel::Viewer,
                    );
                }
            }
        }
        Ok(inbox)
    }

    fn shared_state(&self, thread_item_id: crate::Id) -> DomainResult<SharedThreadState> {
        Ok(self
            .load::<SharedThreadState>(coll::SHARED_THREAD_STATES, &thread_item_id.to_hex())?
            .unwrap_or(SharedThreadState {
                thread_item_id,
                workspace_id: self
                    .mail_thread(thread_item_id)?
                    .map(|t| t.workspace_id)
                    .unwrap_or(crate::Id(0)),
                triage: crate::TriageState::Pending,
                seen: crate::SeenState::Unseen,
                handling: Vec::new(),
            }))
    }

    pub fn shared_thread_state(
        &self,
        thread_item_id: crate::Id,
    ) -> DomainResult<SharedThreadState> {
        self.shared_state(thread_item_id)
    }

    fn require_handler(
        &self,
        ctx: &ActorContext,
        thread: &MailThreadRec,
    ) -> DomainResult<SharedInbox> {
        let inbox_id = thread
            .shared_inbox_id
            .ok_or_else(|| DomainError::not_found("the thread is not in a shared inbox"))?;
        let inbox: SharedInbox = self
            .load(coll::SHARED_INBOXES, &inbox_id.to_hex())?
            .ok_or_else(|| DomainError::not_found("shared inbox not found"))?;
        let connection = self.provider_connection(thread.connection_id)?;
        let is_owner = connection.as_ref().and_then(|c| c.owner_user_id) == Some(ctx.user_id);
        if !is_owner && !inbox.handler_user_ids.contains(&ctx.user_id) {
            return Err(DomainError::unauthorised(
                "only a handler may work this inbox",
            ));
        }
        Ok(inbox)
    }

    /// Collective Done: every handler's entry closes, and the
    /// handling is recorded against the handler who acted.
    pub fn shared_mark_done(
        &self,
        ctx: &ActorContext,
        thread_item_id: crate::Id,
    ) -> DomainResult<SharedThreadState> {
        let thread = self
            .mail_thread(thread_item_id)?
            .ok_or_else(|| DomainError::not_found("mail thread not found"))?;
        let inbox = self.require_handler(ctx, &thread)?;
        let mut state = self.shared_state(thread_item_id)?;
        state.triage = crate::TriageState::Done;
        state
            .handling
            .push((ctx.user_id, "done".to_string(), self.now()));
        self.save(coll::SHARED_THREAD_STATES, &thread_item_id.to_hex(), &state)?;
        for handler in &inbox.handler_user_ids {
            self.mark_done_for_member(ctx.workspace_id, *handler, thread_item_id)?;
        }
        Ok(state)
    }

    /// Collective Seen: any handler opening the thread marks it
    /// seen for all handlers.
    pub fn shared_open_thread(
        &self,
        ctx: &ActorContext,
        thread_item_id: crate::Id,
    ) -> DomainResult<(MailThreadRec, Vec<MailMessageRec>, SharedThreadState)> {
        let (thread, messages) = self.read_mail_thread(ctx, thread_item_id)?;
        if thread.shared_inbox_id.is_none() {
            return Ok((thread, messages, self.shared_state(thread_item_id)?));
        }
        let inbox = self.require_handler(ctx, &thread)?;
        let mut state = self.shared_state(thread_item_id)?;
        state.seen = crate::SeenState::Seen;
        state
            .handling
            .push((ctx.user_id, "opened".to_string(), self.now()));
        self.save(coll::SHARED_THREAD_STATES, &thread_item_id.to_hex(), &state)?;
        for handler in &inbox.handler_user_ids {
            self.mark_seen_for_member(ctx.workspace_id, *handler, thread_item_id)?;
        }
        Ok((thread, messages, state))
    }

    /// A handler leaves: their entries for the inbox's threads are
    /// removed, they receive no new ones, and their handling
    /// history stays in the record.
    pub fn remove_shared_handler(
        &self,
        ctx: &ActorContext,
        connection_id: crate::Id,
        user_id: crate::Id,
    ) -> DomainResult<SharedInbox> {
        let mut inbox = self
            .shared_inbox_for_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("shared inbox not found"))?;
        inbox.handler_user_ids.retain(|h| *h != user_id);
        self.save(coll::SHARED_INBOXES, &inbox.id.to_hex(), &inbox)?;
        let threads: Vec<MailThreadRec> = self
            .scan::<MailThreadRec>(coll::MAIL_THREADS, "")?
            .into_iter()
            .filter(|t| t.connection_id == connection_id)
            .collect();
        for thread in threads {
            self.remove_entry_for_member(ctx.workspace_id, user_id, thread.item_id)?;
        }
        self.shared_inbox_for_connection(connection_id)?
            .ok_or_else(|| DomainError::not_found("shared inbox not found"))
    }
}

// The shell's API client. The shell holds no domain truth: every
// read and write goes through these calls, with the session's
// access token and the current workspace presented on each one.

export interface Session {
  accessToken: string;
  workspaceId: string;
}

const TOKEN_KEY = "intendant.accessToken";
const WORKSPACE_KEY = "intendant.workspaceId";

export function loadSession(): Session | null {
  const accessToken = localStorage.getItem(TOKEN_KEY);
  const workspaceId = localStorage.getItem(WORKSPACE_KEY);
  if (accessToken && workspaceId) return { accessToken, workspaceId };
  if (accessToken) return { accessToken, workspaceId: "" };
  return null;
}

export function saveSession(session: Session | null): void {
  if (session) {
    localStorage.setItem(TOKEN_KEY, session.accessToken);
    if (session.workspaceId) localStorage.setItem(WORKSPACE_KEY, session.workspaceId);
  } else {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(WORKSPACE_KEY);
  }
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public errorClass: string,
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(
  session: Session | null,
  method: string,
  path: string,
  body?: unknown,
): Promise<T> {
  const headers: Record<string, string> = { "content-type": "application/json" };
  if (session?.accessToken) headers["authorization"] = `Bearer ${session.accessToken}`;
  if (session?.workspaceId) headers["x-workspace-id"] = session.workspaceId;
  const response = await fetch(path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await response.text();
  const parsed = text ? JSON.parse(text) : {};
  if (!response.ok) {
    throw new ApiError(
      response.status,
      parsed?.error?.class ?? "service_unavailable",
      parsed?.error?.message ?? `request failed (${response.status})`,
    );
  }
  return parsed as T;
}

export interface InboxEntryView {
  id: string;
  target_item_id: string;
  target_title: string | null;
  target_type: string | null;
  reasons: string[];
  triage: string;
  seen: string;
  classification: string;
  activity_at: number;
  snooze_wake_at: number | null;
}

export const api = {
  requestCode: (email: string) =>
    call<{ code: string }>(null, "POST", "/api/auth/code", { email }),
  redeemCode: (email: string, code: string) =>
    call<{ access_token: string; user: { id: string; email: string; display_name: string } }>(
      null,
      "POST",
      "/api/auth/redeem",
      { email, code },
    ),
  createWorkspace: (session: Session, name: string) =>
    call<{ id: string; name: string }>(session, "POST", "/api/workspaces", { name }),
  session: (session: Session) =>
    call<{ user_id: string; role: string }>(session, "GET", "/api/session"),
  pumpInbox: (session: Session) =>
    call<{ processed: number }>(session, "POST", "/api/inbox/pump"),
  inboxCounts: (session: Session) =>
    call<Record<string, number>>(session, "GET", "/api/inbox/counts"),
  inboxList: (session: Session, view: string, page = 0) =>
    call<{ entries: InboxEntryView[] }>(
      session,
      "GET",
      `/api/inbox?view=${encodeURIComponent(view)}&page=${page}`,
    ),
  inboxDone: (session: Session, entryId: string) =>
    call(session, "POST", `/api/inbox/${entryId}/done`),
  inboxSnooze: (session: Session, entryId: string, wakeAt: number) =>
    call(session, "POST", `/api/inbox/${entryId}/snooze`, { wake_at: wakeAt }),
  inboxReopen: (session: Session, entryId: string) =>
    call(session, "POST", `/api/inbox/${entryId}/reopen`),
  search: (session: Session, text: string) =>
    call<{
      results: {
        item_id: string;
        title: string;
        item_type: string;
        snippet: string | null;
        related: boolean;
      }[];
    }>(session, "GET", `/api/search?text=${encodeURIComponent(text)}`),
  commands: (session: Session, filter: string) =>
    call<{
      commands: { id: string; label: string; enabled: boolean }[];
      recent: { item_id: string; title: string; item_type: string }[];
      people: { user_id: string; display_name: string; email: string }[];
    }>(session, "GET", `/api/commands?filter=${encodeURIComponent(filter)}`),
  createItem: (session: Session, itemType: string, title: string) =>
    call<{ id: string; title: string; item_type: string }>(session, "POST", "/api/items", {
      item_type: itemType,
      title,
    }),
  getLayout: (session: Session, deviceClass: string) =>
    call<{ document: LayoutDocument; updated_at: number }>(
      session,
      "GET",
      `/api/layout?class=${deviceClass}`,
    ),
  putLayout: (session: Session, deviceClass: string, document: LayoutDocument) =>
    call(session, "PUT", "/api/layout", { class: deviceClass, document }),
  tasks: (session: Session, view = "all", groupBy = "none") =>
    call<{ total: number; groups: TaskGroupView[] }>(
      session,
      "GET",
      `/api/tasks?view=${view}&group_by=${groupBy}`,
    ),
  createTask: (session: Session, title: string) =>
    call<TaskView>(session, "POST", "/api/tasks", { title }),
  setTaskStatus: (session: Session, taskId: string, status: string) =>
    call<TaskView>(session, "POST", `/api/tasks/${taskId}/status`, { status }),
  taskComments: (session: Session, taskId: string) =>
    call<{ comments: TaskCommentView[] }>(session, "GET", `/api/tasks/${taskId}/comments`),
  addTaskComment: (session: Session, taskId: string, text: string) =>
    call(session, "POST", `/api/tasks/${taskId}/comments`, { text }),
  documents: (session: Session) =>
    call<{ documents: DocumentView[] }>(session, "GET", "/api/documents"),
  createDocument: (session: Session, name: string, bodyText: string) =>
    call<DocumentView>(session, "POST", "/api/documents", { name, body_text: bodyText }),
  getDocument: (session: Session, documentId: string) =>
    call<{
      document: DocumentView;
      embedded: { state: string; kind: string; summary?: string }[];
      discussion: { id: string; text: string }[];
    }>(session, "GET", `/api/documents/${documentId}`),
  editDocument: (session: Session, documentId: string, bodyText: string) =>
    call<DocumentView>(session, "POST", `/api/documents/${documentId}/edit`, {
      body_text: bodyText,
    }),
  documentComments: (session: Session, documentId: string) =>
    call<{ comments: DocumentCommentView[] }>(
      session,
      "GET",
      `/api/documents/${documentId}/comments`,
    ),
  addDocumentComment: (session: Session, documentId: string, text: string) =>
    call(session, "POST", `/api/documents/${documentId}/comments`, { text }),
  projects: (session: Session) =>
    call<{ projects: ProjectView[] }>(session, "GET", "/api/projects"),
  createProject: (session: Session, name: string) =>
    call<ProjectView>(session, "POST", "/api/projects", { name }),

  messagingSpaces: (session: Session) =>
    call<{ spaces: SpaceView[] }>(session, "GET", "/api/messaging/spaces"),
  messagingDirectory: (session: Session) =>
    call<{ spaces: SpaceView[] }>(session, "GET", "/api/messaging/directory"),
  createChannel: (session: Session, name: string, visibility: string) =>
    call<SpaceView>(session, "POST", "/api/messaging/channels", { name, visibility }),
  joinSpace: (session: Session, spaceId: string) =>
    call<SpaceView>(session, "POST", `/api/messaging/spaces/${spaceId}/join`),
  spaceMessages: (session: Session, spaceId: string, cursor?: number) =>
    call<{ messages: MessageView[]; next_cursor: number | null }>(
      session,
      "GET",
      `/api/messaging/spaces/${spaceId}/messages${cursor ? `?cursor=${cursor}` : ""}`,
    ),
  sendMessage: (session: Session, spaceId: string, text: string, threadRoot?: string) =>
    call<MessageView>(session, "POST", `/api/messaging/spaces/${spaceId}/messages`, {
      text,
      thread_root: threadRoot ?? null,
    }),
  messageThread: (session: Session, messageId: string) =>
    call<{ root: MessageView; replies: MessageReplyView[] }>(
      session,
      "GET",
      `/api/messaging/messages/${messageId}/thread`,
    ),
  reactToMessage: (session: Session, messageId: string, symbol: string) =>
    call<{ present: boolean }>(session, "POST", `/api/messaging/messages/${messageId}/react`, {
      symbol,
    }),
  markSpaceRead: (session: Session, spaceId: string) =>
    call<{ read_position: number }>(session, "POST", `/api/messaging/spaces/${spaceId}/read`),
  setSpacePreference: (session: Session, spaceId: string, preference: string) =>
    call(session, "POST", `/api/messaging/spaces/${spaceId}/preference`, { preference }),
  createDatabase: (session: Session, name: string) =>
    call<{ id: string; name: string }>(session, "POST", "/api/databases", {
      name,
      fields: [
        { name: "name", label: "Name", type: "text" },
        { name: "stage", label: "Stage", type: "select", options: [
          { value: "Prospect", label: "Prospect" },
          { value: "Demo", label: "Demo" },
          { value: "Closed", label: "Closed" },
        ] },
        { name: "revenue", label: "Revenue", type: "number" },
      ],
    }),
  getDatabase: (session: Session, id: string) =>
    call<DatabaseView>(session, "GET", `/api/databases/${id}`),
  databases: (session: Session) =>
    call<{ databases: { id: string; name: string }[] }>(session, "GET", "/api/databases"),
  addDatabaseRow: (session: Session, id: string, values: unknown[]) =>
    call<DatabaseRowView>(session, "POST", `/api/databases/${id}/rows`, { values }),
  files: (session: Session) =>
    call<{ files: FileView[] }>(session, "GET", "/api/files"),
  uploadFile: (session: Session, name: string, contentType: string, contentBase64: string) =>
    call<{ file: FileView }>(session, "POST", "/api/files", {
      name,
      content_type: contentType,
      content_base64: contentBase64,
    }),

  // ---- M3: provider connections + mail ----
  providerConnections: (session: Session) =>
    call<{ connections: ProviderConnectionView[] }>(
      session,
      "GET",
      "/api/provider-connections",
    ),
  connectProvider: (
    session: Session,
    body: Record<string, unknown>,
  ) => call<{ connection: ProviderConnectionView }>(session, "POST", "/api/provider-connections", body),
  connectionStreams: (session: Session, connectionId: string) =>
    call<{ streams: SyncStreamView[] }>(
      session,
      "GET",
      `/api/provider-connections/${connectionId}/streams`,
    ),
  runBackfill: (session: Session, streamId: string) =>
    call<{ stream: SyncStreamView }>(session, "POST", `/api/streams/${streamId}/backfill`),
  disconnectProvider: (session: Session, connectionId: string) =>
    call<{ connection: ProviderConnectionView }>(
      session,
      "POST",
      `/api/provider-connections/${connectionId}/disconnect`,
    ),
  mailThreads: (session: Session) =>
    call<{ threads: MailThreadView[] }>(session, "GET", "/api/mail/threads"),
  mailThread: (session: Session, threadId: string) =>
    call<{ thread: MailThreadView["thread"]; messages: MailMessageView[] }>(
      session,
      "GET",
      `/api/mail/threads/${threadId}`,
    ),
  mailDrafts: (session: Session) =>
    call<{ drafts: MailDraftView[] }>(session, "GET", "/api/mail/drafts"),
  createDraft: (session: Session, body: Record<string, unknown>) =>
    call<{ draft: MailDraftView }>(session, "POST", "/api/mail/drafts", body),
  sendDraft: (session: Session, draftId: string) =>
    call<{ message: MailMessageView }>(session, "POST", `/api/mail/drafts/${draftId}/send`),
  approveDraft: (session: Session, draftId: string) =>
    call<{ draft: MailDraftView }>(session, "POST", `/api/mail/drafts/${draftId}/approve`),
  classificationSensitivity: (session: Session) =>
    call<{ sensitivity: string }>(session, "GET", "/api/mail/classification-sensitivity"),
  setClassificationSensitivity: (session: Session, sensitivity: string) =>
    call<{ sensitivity: string }>(session, "PUT", "/api/mail/classification-sensitivity", {
      sensitivity,
    }),

  // ---- M3: calendar + booking ----
  calendarEvents: (session: Session, from: number, to: number) =>
    call<{ events: CalendarEventView[] }>(
      session,
      "GET",
      `/api/calendar/events?from=${from}&to=${to}`,
    ),
  createEvent: (session: Session, body: Record<string, unknown>) =>
    call<{ event: CalendarEventView }>(session, "POST", "/api/calendar/events", body),
  respondEvent: (session: Session, eventId: string, response: string) =>
    call<{ event: CalendarEventView }>(session, "POST", `/api/calendar/events/${eventId}/respond`, {
      response,
    }),
  cancelEvent: (session: Session, eventId: string) =>
    call<{ event: CalendarEventView }>(session, "POST", `/api/calendar/events/${eventId}/cancel`),
  freeBusy: (session: Session, member: string, from: number, to: number) =>
    call<{ intervals: [number, number][] }>(
      session,
      "GET",
      `/api/calendar/free-busy?member=${member}&from=${from}&to=${to}`,
    ),
  createBookingLink: (session: Session, body: Record<string, unknown>) =>
    call<{ link: BookingLinkView }>(session, "POST", "/api/booking/links", body),
  bookingSlots: (session: Session, linkId: string, day: number) =>
    call<{ slots: [number, number][] }>(
      session,
      "GET",
      `/api/booking/links/${linkId}/slots?day=${day}`,
    ),
  bookSlot: (session: Session, linkId: string, body: Record<string, unknown>) =>
    call<{ booking: BookingOutcomeView }>(session, "POST", `/api/booking/links/${linkId}/book`, body),
  pauseBookingLink: (session: Session, linkId: string, paused: boolean) =>
    call<{ link: BookingLinkView }>(session, "POST", `/api/booking/links/${linkId}/pause`, {
      paused,
    }),

  // ---- M3: CRM ----
  crmSetup: (session: Session) =>
    call<{
      companies_object_id: string;
      contacts_object_id: string;
      opportunities_object_id: string;
    }>(session, "POST", "/api/crm/setup"),
  crmCompanies: (session: Session) =>
    call<{ companies: CrmRecordView[] }>(session, "GET", "/api/crm/companies"),
  crmCreateCompany: (session: Session, name: string, domain: string) =>
    call<{ company: CrmRecordView }>(session, "POST", "/api/crm/companies", { name, domain }),
  crmSetStage: (session: Session, companyId: string, stage: string | null) =>
    call<{ company: CrmRecordView }>(session, "POST", `/api/crm/companies/${companyId}/stage`, {
      stage,
    }),
  crmContacts: (session: Session) =>
    call<{ contacts: CrmRecordView[] }>(session, "GET", "/api/crm/contacts"),
  crmCreateContact: (session: Session, name: string, emails: string[], companyId?: string) =>
    call<{ contact: CrmRecordView }>(session, "POST", "/api/crm/contacts", {
      name,
      emails,
      company_id: companyId,
    }),
  crmTimeline: (session: Session, recordId: string) =>
    call<{ timeline: { target_item_id: string; target_kind: string; source: string; at: number }[] }>(
      session,
      "GET",
      `/api/crm/records/${recordId}/timeline`,
    ),
  crmCreatePipeline: (session: Session, name: string, stages: string[]) =>
    call<{ pipeline: { id: string; name: string; stages: PipelineStageView[] } }>(
      session,
      "POST",
      "/api/crm/pipelines",
      { name, stages },
    ),
  crmBoard: (session: Session, pipelineId: string) =>
    call<{ board: { stage: PipelineStageView; records: CrmRecordView[] }[] }>(
      session,
      "GET",
      `/api/crm/pipelines/${pipelineId}/board`,
    ),
  crmEnrichmentQueue: (session: Session) =>
    call<{ offers: EnrichmentOfferView[] }>(session, "GET", "/api/crm/enrichment-queue"),
  crmApplyEnrichment: (session: Session, offerId: string) =>
    call<{ offer: EnrichmentOfferView }>(session, "POST", `/api/crm/enrichment/${offerId}/apply`),

  // ---- M3: imports ----
  stageImport: (session: Session, body: Record<string, unknown>) =>
    call<{ plan: ImportPlanView }>(session, "POST", "/api/imports/plans", body),
  importPreview: (session: Session, planId: string) =>
    call<{ preview: ImportPreviewEntryView[] }>(
      session,
      "GET",
      `/api/imports/plans/${planId}/preview`,
    ),
  executeImport: (session: Session, planId: string) =>
    call<{ batch: ImportBatchView }>(session, "POST", `/api/imports/plans/${planId}/execute`),
  undoImport: (session: Session, batchId: string) =>
    call<{ batch: ImportBatchView }>(session, "POST", `/api/imports/batches/${batchId}/undo`),
  importFailureReport: (session: Session, batchId: string) =>
    call<{ report: string }>(session, "GET", `/api/imports/batches/${batchId}/failure-report`),

  // ---- M3: plans + export ----
  plans: (session: Session) => call<{ plans: PlanView[] }>(session, "GET", "/api/plans"),
  entitlements: (session: Session) =>
    call<{ status: EntitlementStatusView }>(session, "GET", "/api/entitlements"),
  assignPlan: (session: Session, planId: string, seats: number) =>
    call(session, "POST", "/api/plans/assign", { plan_id: planId, seats }),
  adminUsage: (session: Session) =>
    call<{
      usage: {
        storage_used_bytes: number;
        mail_accounts_used: number;
        member_count: number;
        per_member_files: { member_id: string; file_count: number; file_bytes: number }[];
      };
    }>(session, "GET", "/api/admin/usage"),
  exports: (session: Session) =>
    call<{ exports: ExportSummaryView[] }>(session, "GET", "/api/exports"),
  createExport: (session: Session) =>
    call<{ export: ExportSummaryView }>(session, "POST", "/api/exports"),
  verifyExport: (session: Session, exportId: string) =>
    call<{ verified: boolean }>(session, "POST", `/api/exports/${exportId}/verify`),
  downloadExport: (session: Session, exportId: string) =>
    call<{ artefact: string }>(session, "GET", `/api/exports/${exportId}/download`),
  deleteExport: (session: Session, exportId: string) =>
    call(session, "POST", `/api/exports/${exportId}/delete`),

  // ---- M5: realtime, presence, links, restore ----
  // The subscription is a long-poll against the member's
  // checkpoint: pass the last `next` received; the answer is the
  // events after it, in order, plus the stream's health.
  syncPoll: (session: Session, after: number, waitMs: number) =>
    call<SyncDelivery>(session, "GET", `/api/sync/poll?after=${after}&wait_ms=${waitMs}`),
  presenceHeartbeat: (
    session: Session,
    itemId: string,
    surface: string,
    detail?: unknown,
  ) =>
    call<{ roster: PresenceView[] }>(session, "POST", "/api/presence/heartbeat", {
      item_id: itemId,
      surface,
      detail: detail ?? null,
    }),
  presenceRoster: (session: Session, itemId: string) =>
    call<{ roster: PresenceView[] }>(session, "GET", `/api/presence?item_id=${itemId}`),
  presenceLeave: (session: Session, itemId: string) =>
    call(session, "POST", "/api/presence/leave", { item_id: itemId }),
  resolveLink: (session: Session, link: string) =>
    call<DeepLinkResolutionView>(
      session,
      "GET",
      `/api/resolve?link=${encodeURIComponent(link)}`,
    ),
  restoreLayout: (session: Session, device: "desktop" | "mobile") =>
    call<{ document: unknown }>(session, "GET", `/api/layout/restore?device=${device}`),
};

export interface SyncEventView {
  seq: number;
  workspace_id: string;
  kind: string;
  actor_id: string | null;
  at: number;
  data: unknown;
}

export interface SyncDelivery {
  events: SyncEventView[];
  next: number;
  has_more: boolean;
  health: "current" | "diverged";
}

export interface PresenceView {
  user_id: string;
  surface: string;
  detail: unknown;
  last_seen_at: number;
}

export interface DeepLinkResolutionView {
  resolution:
    | "open_item"
    | "open_surface"
    | "switch_workspace"
    | "indistinguishable"
    | "malformed";
  item_id?: string;
  item_type?: string;
  title?: string;
  surface?: string;
  workspace_id?: string;
  notice?: string;
}

/// The shell's connection presentation (S26's offline and
/// reconnection rules). The shell never queues mutations
/// client-side: a write is a call, and a failed call is a
/// visible failure — nothing is ever silently dropped or
/// applied later without the member seeing it. What this
/// tracks is the live channel's health, so the shell can show
/// "live", "reconnecting", or "offline" honestly:
///
/// - a successful poll (or any successful call) is `live`;
/// - a failed poll is `reconnecting` while retries continue;
/// - after `offlineAfterMs` without a success it is `offline`,
///   and the next success returns it to `live` with a poll from
///   the last checkpoint, so reconnection replays exactly what
///   was missed — no gap, no duplicate application.
export class LiveConnection {
  state: "live" | "reconnecting" | "offline" = "live";
  checkpoint = 0;
  private lastSuccessAt = 0;
  private readonly offlineAfterMs: number;

  constructor(offlineAfterMs = 30_000) {
    this.offlineAfterMs = offlineAfterMs;
    this.lastSuccessAt = Date.now();
  }

  noteSuccess(next: number): void {
    this.checkpoint = next;
    this.lastSuccessAt = Date.now();
    this.state = "live";
  }

  noteFailure(): void {
    this.state =
      Date.now() - this.lastSuccessAt >= this.offlineAfterMs
        ? "offline"
        : "reconnecting";
  }
}

export interface ProviderConnectionView {
  id: string;
  kind: string;
  provider: string;
  external_account: string;
  scope: string[];
  state: string;
  source_disconnected: boolean;
  parse_failures: number;
}

export interface SyncStreamView {
  id: string;
  external_object_id: string;
  state: string;
  backfill_complete: boolean;
  last_success_at: number | null;
  last_error: string | null;
}

export interface MailThreadView {
  thread: {
    item_id: string;
    subject: string;
    folder: string;
    connection_id: string;
    last_activity_at: number;
  };
  sync_partial: boolean;
  source_disconnected: boolean;
}

export interface MailMessageView {
  id: string;
  from: string;
  to: string[];
  subject: string;
  body: string;
  sent_at: number;
  direction: string;
  folder: string;
}

export interface MailDraftView {
  id: string;
  subject: string;
  to: string[];
  body: string;
  state: string;
  author_is_agent: boolean;
  last_send_error: string | null;
  send_blocked: boolean;
}


export interface CalendarEventView {
  item_id: string;
  title: string;
  start_ms: number;
  end_ms: number;
  all_day: boolean;
  busy: boolean;
  state: string;
  organizer_email: string;
  attendees: { email: string; response: string }[];
  association_flag: string | null;
}

export interface BookingLinkView {
  item_id: string;
  title: string;
  kind: string;
  duration_minutes: number;
  paused: boolean;
  expires_at: number | null;
}

export interface BookingOutcomeView {
  event: CalendarEventView;
  contact_item_id: string | null;
  association_flag: string | null;
}


export interface CrmRecordView {
  id: string;
  cells: Record<string, unknown>;
}

export interface PipelineStageView {
  id: string;
  label: string;
}

export interface EnrichmentOfferView {
  id: string;
  record_id: string;
  field_name: string;
  source: string;
  status: string;
}


export interface ImportPlanView {
  id: string;
  source_kind: string;
  executed: boolean;
}

export interface ImportPreviewEntryView {
  source_id: string;
  class: string;
  reason: string;
}

export interface ImportBatchView {
  item_id: string;
  state: string;
  notification: string | null;
  outcomes: { source_id: string; outcome: string; reason: string }[];
}


export interface PlanView {
  id: string;
  name: string;
  price_cents_annual: number;
  price_cents_monthly: number | null;
  storage_bytes_per_seat: number;
  connected_mail_accounts: number | null;
  ai_credits_per_seat_month: number;
}

export interface EntitlementStatusView {
  plan: PlanView;
  seats: number;
  storage_used_bytes: number;
  storage_limit_bytes: number;
  mail_accounts_used: number;
  mail_accounts_limit: number | null;
  ai_credits_per_seat_month: number;
}

export interface ExportSummaryView {
  item_id: string;
  state: string;
  as_of: number;
  manifest: { class: string; count: number; format: string }[];
  failure_reason: string | null;
}

export interface FileView {
  item_id: string;
  name: string;
  content_type: string;
  size: number;
  state: string;
  preview_available: boolean;
}

export interface PaneState {
  surface: string;
  item_id?: string;
  arg?: string;
}

export interface LayoutDocument {
  panes: PaneState[];
  focused: number;
}

export interface TaskView {
  id: string;
  title: string;
  description_text: string;
  status: string;
  priority: string | null;
  creator_id: string;
  project_id: string | null;
  team_shared: boolean;
  created_at: number;
  updated_at: number;
}

export interface TaskGroupView {
  label: string;
  tasks: TaskView[];
}

export interface TaskCommentView {
  id: string;
  author_id: string;
  text: string;
  system_ref: string | null;
  created_at: number;
  edited_at: number | null;
}

export interface DocumentView {
  id: string;
  name: string;
  body_text: string;
  folder_id: string | null;
  owner_id: string;
  created_at: number;
  updated_at: number;
}

export interface DocumentCommentView {
  id: string;
  author_id: string;
  text: string;
  resolved: boolean;
  anchor: { kind: string; detached?: boolean };
  created_at: number;
}

export interface ProjectView {
  id: string;
  name: string;
  status: string;
  priority: string | null;
  team_shared: boolean;
}

export interface SpaceView {
  id: string;
  kind: string;
  visibility: string | null;
  name: string;
  picture: string | null;
  archived: boolean;
  unread_count?: number;
}

export interface MessageReplyView {
  id: string;
  author_id: string;
  text: string;
  position: number;
  created_at: number;
}

export interface MessageView {
  id: string;
  space_id: string;
  author_id: string;
  author_kind: string;
  text: string;
  thread_root: string | null;
  position: number;
  edited_at: number | null;
  deleted: boolean;
  created_at: number;
  reply_count: number;
  collapsed_count: number;
  inline_replies: MessageReplyView[];
  reactions: { symbol: string; count: number; mine: boolean }[];
}

export interface DatabaseFieldView {
  id: string;
  name: string;
  label: string;
  type: string;
  system: boolean;
  options?: { value: string; label: string; active?: boolean }[];
}

export interface DatabaseRowView {
  id: string;
  label: string;
  values: Record<string, { type: string; value: unknown } | null>;
  /** The server's bidirectional relation view: per relation
      field, entries naming the linked records (a variant
      object carrying label + target_id, or a bare id). */
  relations?: Record<string, unknown[]>;
}

export interface DatabaseView {
  database: { id: string; name: string; label_field_id: string };
  fields: DatabaseFieldView[];
  rows: DatabaseRowView[];
}

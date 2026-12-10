// The shell's API client. The shell holds no domain truth: every
// read and write goes through these calls, with the session's
// access token and the current workspace presented on each one.

// Wire types are generated from the server's protocol views
// (crates/core-protocol) by ts-rs into ./api-types.ts — never
// hand-edit that file, and never redeclare a wire shape here.
// The aliases below keep the shell's historical names working
// over the generated types.
import type {
  ArtefactResponse,
  BoardResponse,
  BookingLinkResponse,
  BookingLinkRec as BookingLinkView,
  BookingOutcome as BookingOutcomeView,
  BookingResponse,
  CalendarEventRec as CalendarEventView,
  CodeResponse,
  CommandMenuView,
  CommentsResponse,
  CompaniesResponse,
  CompanyResponse,
  ConnectionsResponse,
  ConnectionResponse,
  ContactsResponse,
  ContactResponse,
  CrmSetupView,
  DatabaseDetailView,
  DatabaseView as DatabaseSummaryView,
  DatabasesResponse,
  DbRecord as CrmRecordView,
  DiscussionCommentView as TaskCommentView,
  DocumentCommentsResponse,
  DocumentReadView,
  DocumentView,
  DocumentsResponse,
  DomainEvent as SyncEventView,
  DraftResponse,
  DraftsResponse,
  EnrichmentOffer as EnrichmentOfferView,
  EntitlementResponse,
  EntitlementStatus as EntitlementStatusView,
  EventResponse,
  EventsResponse,
  ExportRecordView as ExportSummaryView,
  ExportResponse,
  ExportsResponse,
  FieldView as DatabaseFieldView,
  FileRecord as FileView,
  FileResponse,
  FilesResponse,
  ImportBatch as ImportBatchView,
  ImportBatchResponse,
  ImportPlan as ImportPlanView,
  ImportPlanResponse,
  ImportPreviewResponse,
  ImportReportResponse,
  InboxCountsView,
  InboxEntriesResponse,
  InboxEntryView,
  InlineReplyView as MessageReplyView,
  IntervalsResponse,
  ItemRefView,
  LayoutView,
  MailDraft as MailDraftView,
  MailMessageRec as MailMessageView,
  MailMessageResponse,
  MailThreadReadResponse,
  MailThreadView,
  MailThreadsResponse,
  MessageView,
  MessagesPageView,
  OfferResponse,
  OffersResponse,
  PipelineResponse,
  PipelineStage as PipelineStageView,
  PlanDefinition as PlanView,
  PlansResponse,
  PresentResponse,
  PreviewEntry as ImportPreviewEntryView,
  ProcessedResponse,
  ProjectView,
  ProjectsResponse,
  ProviderConnection as ProviderConnectionView,
  ReadPositionResponse,
  RedeemResponse,
  ResolutionView,
  RosterResponse,
  RowView as DatabaseRowView,
  SearchResponse,
  SensitivityResponse,
  SlotsResponse,
  SessionView,
  SharedPresence as PresenceView,
  SpaceView,
  SpacesResponse,
  StreamResponse,
  StreamsResponse,
  SyncPollResponse,
  SyncStream as SyncStreamView,
  TaskGroupView,
  TaskPageView,
  TaskView,
  ThreadView,
  TimelineEntry,
  TimelineResponse,
  UsageResponse,
  VerifiedResponse,
  WorkspaceCreatedView,
} from "./api-types";

export type {
  BookingLinkView,
  BookingOutcomeView,
  CalendarEventView,
  CrmRecordView,
  DatabaseFieldView,
  DatabaseRowView,
  DatabaseDetailView as DatabaseView,
  DocumentView,
  EnrichmentOfferView,
  EntitlementStatusView,
  ExportSummaryView,
  FileView,
  ImportBatchView,
  ImportPlanView,
  ImportPreviewEntryView,
  InboxEntryView,
  MailDraftView,
  MailMessageView,
  MailThreadView,
  MessageReplyView,
  MessageView,
  PipelineStageView,
  PlanView,
  PresenceView,
  ProjectView,
  ProviderConnectionView,
  SpaceView,
  SyncEventView,
  SyncPollResponse as SyncDelivery,
  SyncStreamView,
  TaskCommentView,
  TaskGroupView,
  TaskView,
  TimelineEntry,
};
export type DeepLinkResolutionView = ResolutionView;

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

export const api = {
  requestCode: (email: string) =>
    call<CodeResponse>(null, "POST", "/api/auth/code", { email }),
  redeemCode: (email: string, code: string) =>
    call<RedeemResponse>(null, "POST", "/api/auth/redeem", { email, code }),
  createWorkspace: (session: Session, name: string) =>
    call<WorkspaceCreatedView>(session, "POST", "/api/workspaces", { name }),
  session: (session: Session) =>
    call<SessionView>(session, "GET", "/api/session"),
  pumpInbox: (session: Session) =>
    call<ProcessedResponse>(session, "POST", "/api/inbox/pump"),
  inboxCounts: (session: Session) =>
    call<InboxCountsView>(session, "GET", "/api/inbox/counts"),
  inboxList: (session: Session, view: string, page = 0) =>
    call<InboxEntriesResponse>(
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
    call<SearchResponse>(session, "GET", `/api/search?text=${encodeURIComponent(text)}`),
  commands: (session: Session, filter: string) =>
    call<CommandMenuView>(session, "GET", `/api/commands?filter=${encodeURIComponent(filter)}`),
  createItem: (session: Session, itemType: string, title: string) =>
    call<ItemRefView>(session, "POST", "/api/items", {
      item_type: itemType,
      title,
    }),
  getLayout: async (session: Session, deviceClass: string) => {
    // The layout document is opaque to the server; its internal
    // shape (panes, focus) is the shell's own contract, so the
    // generated `unknown` is narrowed here, in exactly one place.
    const res = await call<LayoutView>(
      session,
      "GET",
      `/api/layout?class=${deviceClass}`,
    );
    return { document: res.document as LayoutDocument, updated_at: res.updated_at };
  },
  putLayout: (session: Session, deviceClass: string, document: LayoutDocument) =>
    call(session, "PUT", "/api/layout", { class: deviceClass, document }),
  tasks: (session: Session, view = "all", groupBy = "none") =>
    call<TaskPageView>(
      session,
      "GET",
      `/api/tasks?view=${view}&group_by=${groupBy}`,
    ),
  createTask: (session: Session, title: string) =>
    call<TaskView>(session, "POST", "/api/tasks", { title }),
  setTaskStatus: (session: Session, taskId: string, status: string) =>
    call<TaskView>(session, "POST", `/api/tasks/${taskId}/status`, { status }),
  taskComments: (session: Session, taskId: string) =>
    call<CommentsResponse>(session, "GET", `/api/tasks/${taskId}/comments`),
  addTaskComment: (session: Session, taskId: string, text: string) =>
    call(session, "POST", `/api/tasks/${taskId}/comments`, { text }),
  documents: (session: Session) =>
    call<DocumentsResponse>(session, "GET", "/api/documents"),
  createDocument: (session: Session, name: string, bodyText: string) =>
    call<DocumentView>(session, "POST", "/api/documents", { name, body_text: bodyText }),
  getDocument: (session: Session, documentId: string) =>
    call<DocumentReadView>(session, "GET", `/api/documents/${documentId}`),
  editDocument: (session: Session, documentId: string, bodyText: string) =>
    call<DocumentView>(session, "POST", `/api/documents/${documentId}/edit`, {
      body_text: bodyText,
    }),
  documentComments: (session: Session, documentId: string) =>
    call<DocumentCommentsResponse>(
      session,
      "GET",
      `/api/documents/${documentId}/comments`,
    ),
  addDocumentComment: (session: Session, documentId: string, text: string) =>
    call(session, "POST", `/api/documents/${documentId}/comments`, { text }),
  projects: (session: Session) =>
    call<ProjectsResponse>(session, "GET", "/api/projects"),
  createProject: (session: Session, name: string) =>
    call<ProjectView>(session, "POST", "/api/projects", { name }),

  messagingSpaces: (session: Session) =>
    call<SpacesResponse>(session, "GET", "/api/messaging/spaces"),
  messagingDirectory: (session: Session) =>
    call<SpacesResponse>(session, "GET", "/api/messaging/directory"),
  createChannel: (session: Session, name: string, visibility: string) =>
    call<SpaceView>(session, "POST", "/api/messaging/channels", { name, visibility }),
  joinSpace: (session: Session, spaceId: string) =>
    call<SpaceView>(session, "POST", `/api/messaging/spaces/${spaceId}/join`),
  spaceMessages: (session: Session, spaceId: string, cursor?: number) =>
    call<MessagesPageView>(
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
    call<ThreadView>(
      session,
      "GET",
      `/api/messaging/messages/${messageId}/thread`,
    ),
  reactToMessage: (session: Session, messageId: string, symbol: string) =>
    call<PresentResponse>(session, "POST", `/api/messaging/messages/${messageId}/react`, {
      symbol,
    }),
  markSpaceRead: (session: Session, spaceId: string) =>
    call<ReadPositionResponse>(session, "POST", `/api/messaging/spaces/${spaceId}/read`),
  setSpacePreference: (session: Session, spaceId: string, preference: string) =>
    call(session, "POST", `/api/messaging/spaces/${spaceId}/preference`, { preference }),
  createDatabase: (session: Session, name: string) =>
    call<DatabaseSummaryView>(session, "POST", "/api/databases", {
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
    call<DatabaseDetailView>(session, "GET", `/api/databases/${id}`),
  databases: (session: Session) =>
    call<DatabasesResponse>(session, "GET", "/api/databases"),
  addDatabaseRow: (session: Session, id: string, values: unknown[]) =>
    call<DatabaseRowView>(session, "POST", `/api/databases/${id}/rows`, { values }),
  files: (session: Session) =>
    call<FilesResponse>(session, "GET", "/api/files"),
  uploadFile: (session: Session, name: string, contentType: string, contentBase64: string) =>
    call<FileResponse>(session, "POST", "/api/files", {
      name,
      content_type: contentType,
      content_base64: contentBase64,
    }),

  // ---- M3: provider connections + mail ----
  providerConnections: (session: Session) =>
    call<ConnectionsResponse>(session, "GET", "/api/provider-connections"),
  connectProvider: (
    session: Session,
    body: Record<string, unknown>,
  ) => call<ConnectionResponse>(session, "POST", "/api/provider-connections", body),
  connectionStreams: (session: Session, connectionId: string) =>
    call<StreamsResponse>(
      session,
      "GET",
      `/api/provider-connections/${connectionId}/streams`,
    ),
  runBackfill: (session: Session, streamId: string) =>
    call<StreamResponse>(session, "POST", `/api/streams/${streamId}/backfill`),
  disconnectProvider: (session: Session, connectionId: string) =>
    call<ConnectionResponse>(
      session,
      "POST",
      `/api/provider-connections/${connectionId}/disconnect`,
    ),
  mailThreads: (session: Session) =>
    call<MailThreadsResponse>(session, "GET", "/api/mail/threads"),
  mailThread: (session: Session, threadId: string) =>
    call<MailThreadReadResponse>(
      session,
      "GET",
      `/api/mail/threads/${threadId}`,
    ),
  mailDrafts: (session: Session) =>
    call<DraftsResponse>(session, "GET", "/api/mail/drafts"),
  createDraft: (session: Session, body: Record<string, unknown>) =>
    call<DraftResponse>(session, "POST", "/api/mail/drafts", body),
  sendDraft: (session: Session, draftId: string) =>
    call<MailMessageResponse>(session, "POST", `/api/mail/drafts/${draftId}/send`),
  approveDraft: (session: Session, draftId: string) =>
    call<DraftResponse>(session, "POST", `/api/mail/drafts/${draftId}/approve`),
  classificationSensitivity: (session: Session) =>
    call<SensitivityResponse>(session, "GET", "/api/mail/classification-sensitivity"),
  setClassificationSensitivity: (session: Session, sensitivity: string) =>
    call<SensitivityResponse>(session, "PUT", "/api/mail/classification-sensitivity", {
      sensitivity,
    }),

  // ---- M3: calendar + booking ----
  calendarEvents: (session: Session, from: number, to: number) =>
    call<EventsResponse>(
      session,
      "GET",
      `/api/calendar/events?from=${from}&to=${to}`,
    ),
  createEvent: (session: Session, body: Record<string, unknown>) =>
    call<EventResponse>(session, "POST", "/api/calendar/events", body),
  respondEvent: (session: Session, eventId: string, response: string) =>
    call<EventResponse>(session, "POST", `/api/calendar/events/${eventId}/respond`, {
      response,
    }),
  cancelEvent: (session: Session, eventId: string) =>
    call<EventResponse>(session, "POST", `/api/calendar/events/${eventId}/cancel`),
  freeBusy: (session: Session, member: string, from: number, to: number) =>
    call<IntervalsResponse>(
      session,
      "GET",
      `/api/calendar/free-busy?member=${member}&from=${from}&to=${to}`,
    ),
  createBookingLink: (session: Session, body: Record<string, unknown>) =>
    call<BookingLinkResponse>(session, "POST", "/api/booking/links", body),
  bookingSlots: (session: Session, linkId: string, day: number) =>
    call<SlotsResponse>(
      session,
      "GET",
      `/api/booking/links/${linkId}/slots?day=${day}`,
    ),
  bookSlot: (session: Session, linkId: string, body: Record<string, unknown>) =>
    call<BookingResponse>(session, "POST", `/api/booking/links/${linkId}/book`, body),
  pauseBookingLink: (session: Session, linkId: string, paused: boolean) =>
    call<BookingLinkResponse>(session, "POST", `/api/booking/links/${linkId}/pause`, {
      paused,
    }),

  // ---- M3: CRM ----
  crmSetup: (session: Session) =>
    call<CrmSetupView>(session, "POST", "/api/crm/setup"),
  crmCompanies: (session: Session) =>
    call<CompaniesResponse>(session, "GET", "/api/crm/companies"),
  crmCreateCompany: (session: Session, name: string, domain: string) =>
    call<CompanyResponse>(session, "POST", "/api/crm/companies", { name, domain }),
  crmSetStage: (session: Session, companyId: string, stage: string | null) =>
    call<CompanyResponse>(session, "POST", `/api/crm/companies/${companyId}/stage`, {
      stage,
    }),
  crmContacts: (session: Session) =>
    call<ContactsResponse>(session, "GET", "/api/crm/contacts"),
  crmCreateContact: (session: Session, name: string, emails: string[], companyId?: string) =>
    call<ContactResponse>(session, "POST", "/api/crm/contacts", {
      name,
      emails,
      company_id: companyId,
    }),
  crmTimeline: (session: Session, recordId: string) =>
    call<TimelineResponse>(
      session,
      "GET",
      `/api/crm/records/${recordId}/timeline`,
    ),
  crmCreatePipeline: (session: Session, name: string, stages: string[]) =>
    call<PipelineResponse>(
      session,
      "POST",
      "/api/crm/pipelines",
      { name, stages },
    ),
  crmBoard: (session: Session, pipelineId: string) =>
    call<BoardResponse>(
      session,
      "GET",
      `/api/crm/pipelines/${pipelineId}/board`,
    ),
  crmEnrichmentQueue: (session: Session) =>
    call<OffersResponse>(session, "GET", "/api/crm/enrichment-queue"),
  crmApplyEnrichment: (session: Session, offerId: string) =>
    call<OfferResponse>(session, "POST", `/api/crm/enrichment/${offerId}/apply`),

  // ---- M3: imports ----
  stageImport: (session: Session, body: Record<string, unknown>) =>
    call<ImportPlanResponse>(session, "POST", "/api/imports/plans", body),
  importPreview: (session: Session, planId: string) =>
    call<ImportPreviewResponse>(
      session,
      "GET",
      `/api/imports/plans/${planId}/preview`,
    ),
  executeImport: (session: Session, planId: string) =>
    call<ImportBatchResponse>(session, "POST", `/api/imports/plans/${planId}/execute`),
  undoImport: (session: Session, batchId: string) =>
    call<ImportBatchResponse>(session, "POST", `/api/imports/batches/${batchId}/undo`),
  importFailureReport: (session: Session, batchId: string) =>
    call<ImportReportResponse>(session, "GET", `/api/imports/batches/${batchId}/failure-report`),

  // ---- M3: plans + export ----
  plans: (session: Session) => call<PlansResponse>(session, "GET", "/api/plans"),
  entitlements: (session: Session) =>
    call<EntitlementResponse>(session, "GET", "/api/entitlements"),
  assignPlan: (session: Session, planId: string, seats: number) =>
    call(session, "POST", "/api/plans/assign", { plan_id: planId, seats }),
  adminUsage: (session: Session) =>
    call<UsageResponse>(session, "GET", "/api/admin/usage"),
  exports: (session: Session) =>
    call<ExportsResponse>(session, "GET", "/api/exports"),
  createExport: (session: Session) =>
    call<ExportResponse>(session, "POST", "/api/exports"),
  verifyExport: (session: Session, exportId: string) =>
    call<VerifiedResponse>(session, "POST", `/api/exports/${exportId}/verify`),
  downloadExport: (session: Session, exportId: string) =>
    call<ArtefactResponse>(session, "GET", `/api/exports/${exportId}/download`),
  deleteExport: (session: Session, exportId: string) =>
    call(session, "POST", `/api/exports/${exportId}/delete`),

  // ---- M5: realtime, presence, links, restore ----
  // The subscription is a long-poll against the member's
  // checkpoint: pass the last `next` received; the answer is the
  // events after it, in order, plus the stream's health.
  syncPoll: (session: Session, after: number, waitMs: number) =>
    call<SyncPollResponse>(session, "GET", `/api/sync/poll?after=${after}&wait_ms=${waitMs}`),
  presenceHeartbeat: (
    session: Session,
    itemId: string,
    surface: string,
    detail?: unknown,
  ) =>
    call<RosterResponse>(session, "POST", "/api/presence/heartbeat", {
      item_id: itemId,
      surface,
      detail: detail ?? null,
    }),
  presenceRoster: (session: Session, itemId: string) =>
    call<RosterResponse>(session, "GET", `/api/presence?item_id=${itemId}`),
  presenceLeave: (session: Session, itemId: string) =>
    call(session, "POST", "/api/presence/leave", { item_id: itemId }),
  resolveLink: (session: Session, link: string) =>
    call<ResolutionView>(
      session,
      "GET",
      `/api/resolve?link=${encodeURIComponent(link)}`,
    ),
  restoreLayout: (session: Session, device: "desktop" | "mobile") =>
    call<{ document: unknown }>(session, "GET", `/api/layout/restore?device=${device}`),
};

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





export interface PaneState {
  surface: string;
  item_id?: string;
  arg?: string;
}

export interface LayoutDocument {
  panes: PaneState[];
  focused: number;
}

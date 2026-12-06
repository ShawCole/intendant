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
  files: (session: Session) =>
    call<{ files: FileView[] }>(session, "GET", "/api/files"),
  uploadFile: (session: Session, name: string, contentType: string, contentBase64: string) =>
    call<{ file: FileView }>(session, "POST", "/api/files", {
      name,
      content_type: contentType,
      content_base64: contentBase64,
    }),
};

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

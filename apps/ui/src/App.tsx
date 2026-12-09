import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  ApiError,
  InboxEntryView,
  LayoutDocument,
  loadSession,
  MessageReplyView,
  MessageView,
  BookingLinkView,
  CalendarEventView,
  CrmRecordView,
  EnrichmentOfferView,
  EntitlementStatusView,
  ExportSummaryView,
  ImportBatchView,
  ImportPreviewEntryView,
  PlanView,
  DatabaseView,
  MailDraftView,
  MailMessageView,
  MailThreadView,
  PaneState,
  ProviderConnectionView,
  SyncStreamView,
  SpaceView,
  saveSession,
  Session,
} from "./api";
import {
  GO_SEQUENCE_WINDOW_MS,
  GO_TO,
  goToFor,
  INBOX_BINDINGS,
  isTypingTarget,
  SHELL_BINDINGS,
} from "./keymap";
import {
  CreateAffordance,
  CreateMenuModal,
  Icon,
  IconRail,
  PrimaryButton,
  SidebarGroups,
  TopBar,
  WorkspaceSwitcher,
  type CreateType,
  type IconName,
  type RailItem,
  type SidebarGroup,
} from "./components";

const DEVICE_CLASS = "desktop";
const MAX_PANES = 6;

// The shell's surface set, in rail order. The rail shows the
// icons (with name tooltips); the pane beside it shows the
// selected surface's own structure — never this list again
// (Stage 1.1, Shaw's directive: the two menus must not
// mirror one another).
const SHELL_SURFACES: {
  surface: string;
  label: string;
  icon: IconName;
  arg?: string;
}[] = [
  { surface: "inbox", label: "Inbox", icon: "inbox", arg: "default" },
  { surface: "files", label: "Files", icon: "folder" },
  { surface: "tasks", label: "Tasks", icon: "tasks" },
  { surface: "documents", label: "Documents", icon: "document" },
  { surface: "messages", label: "Messages", icon: "chat" },
  { surface: "mail", label: "Mail", icon: "mail" },
  { surface: "calendar", label: "Calendar", icon: "calendar" },
  { surface: "crm", label: "CRM", icon: "building" },
  { surface: "imports", label: "Imports", icon: "import" },
  { surface: "export", label: "Export", icon: "export" },
  { surface: "databases", label: "Databases", icon: "database" },
  { surface: "search", label: "Search", icon: "search" },
];

// The create menu's types in the live shell: the subset of
// the evidenced type set whose creation lives on a surface
// this build has. Picking a type opens that surface, where
// its own creation flow runs (recorded divergence).
const SHELL_CREATE_TYPES: CreateType[] = [
  {
    id: "document",
    name: "Document",
    description: "A collaborative document with history and comments.",
    icon: "document",
  },
  {
    id: "database",
    name: "Database",
    description:
      "A structured set of records with fields you define, shown in tables and boards.",
    icon: "database",
  },
  {
    id: "task",
    name: "Task",
    description: "A unit of work with a status, a priority, and an owner.",
    icon: "tasks",
  },
  {
    id: "channel",
    name: "Channel",
    description: "A shared conversation space for a team or a topic.",
    icon: "chat",
  },
  {
    id: "email",
    name: "Email",
    description: "A new message in the shared inbox.",
    icon: "mail",
  },
  {
    id: "folder",
    name: "Folder",
    description: "A container that groups files and documents.",
    icon: "folder",
  },
];

const CREATE_SURFACE: Record<string, PaneState> = {
  document: { surface: "documents" },
  database: { surface: "databases" },
  task: { surface: "tasks" },
  channel: { surface: "messages" },
  email: { surface: "mail" },
  folder: { surface: "files" },
};

type ThemePref = "light" | "dark" | "device";

function useTheme(): [string, (t: ThemePref) => void] {
  const [pref, setPref] = useState<ThemePref>(
    () => (localStorage.getItem("intendant.theme") as ThemePref) || "device",
  );
  const [systemDark, setSystemDark] = useState(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (e: MediaQueryListEvent) => setSystemDark(e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);
  const theme = pref === "device" ? (systemDark ? "dark" : "light") : pref;
  const choose = (t: ThemePref) => {
    localStorage.setItem("intendant.theme", t);
    setPref(t);
  };
  return [theme, choose];
}

export default function App() {
  const [session, setSession] = useState<Session | null>(() => loadSession());
  const [theme, chooseTheme] = useTheme();
  if (!session || !session.workspaceId) {
    return (
      <div className="app" data-theme={theme}>
        <SignIn
          existing={session}
          onSignedIn={(s) => {
            saveSession(s);
            setSession(s);
          }}
        />
      </div>
    );
  }
  return (
    <div className="app" data-theme={theme}>
      <Shell
        session={session}
        theme={theme}
        chooseTheme={chooseTheme}
        onSignOut={() => {
          saveSession(null);
          localStorage.removeItem("intendant.theme");
          setSession(null);
        }}
      />
    </div>
  );
}

function SignIn({
  existing,
  onSignedIn,
}: {
  existing: Session | null;
  onSignedIn: (s: Session) => void;
}) {
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [devCode, setDevCode] = useState<string | null>(null);
  const [workspaceName, setWorkspaceName] = useState("");
  const [token, setToken] = useState<string | null>(existing?.accessToken ?? null);
  const [error, setError] = useState<string | null>(null);

  const requestCode = async () => {
    setError(null);
    try {
      const result = await api.requestCode(email);
      // Development surface: the server returns the code because
      // this deployment has no mail transport.
      setDevCode(result.code);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };
  const redeem = async () => {
    setError(null);
    try {
      const result = await api.redeemCode(email, code);
      setToken(result.access_token);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };
  const createWorkspace = async () => {
    if (!token) return;
    setError(null);
    try {
      const ws = await api.createWorkspace(
        { accessToken: token, workspaceId: "" },
        workspaceName || "My Workspace",
      );
      // The shell's workspace switcher shows the name the
      // member chose; the session record carries only the id,
      // so the name is kept alongside it on this device.
      localStorage.setItem("intendant.workspaceName", ws.name);
      onSignedIn({ accessToken: token, workspaceId: ws.id });
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  return (
    <div className="signin">
      <h1>Intendant</h1>
      {error && <p className="error">{error}</p>}
      {!token && (
        <>
          <label>
            Email
            <input value={email} onChange={(e) => setEmail(e.target.value)} type="email" />
          </label>
          <PrimaryButton onClick={() => void requestCode()}>
            Send sign-in code
          </PrimaryButton>
          {devCode && (
            <p className="notice">
              Development build: your code is <strong>{devCode}</strong> (a production
              deployment mails it instead).
            </p>
          )}
          <label>
            Code
            <input value={code} onChange={(e) => setCode(e.target.value)} />
          </label>
          <PrimaryButton onClick={() => void redeem()}>Sign in</PrimaryButton>
        </>
      )}
      {token && (
        <>
          <p className="notice">Signed in. Create your first workspace:</p>
          <label>
            Workspace name
            <input
              value={workspaceName}
              onChange={(e) => setWorkspaceName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void createWorkspace();
              }}
            />
          </label>
          <PrimaryButton onClick={() => void createWorkspace()}>
            Create workspace
          </PrimaryButton>
        </>
      )}
    </div>
  );
}

interface ShellProps {
  session: Session;
  theme: string;
  chooseTheme: (t: ThemePref) => void;
  onSignOut: () => void;
}

function Shell({ session, theme, chooseTheme, onSignOut }: ShellProps) {
  const [layout, setLayout] = useState<LayoutDocument | null>(null);
  const [counts, setCounts] = useState<Record<string, number>>({});
  const [overlay, setOverlay] = useState<"none" | "commands" | "keymap">("none");
  const [createOpen, setCreateOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const gPending = useRef<number>(0);
  const saveTimer = useRef<number | undefined>(undefined);

  const refreshCounts = useCallback(async () => {
    try {
      setCounts(await api.inboxCounts(session));
    } catch {
      // Counts are an indicator; a failure leaves the last values.
    }
  }, [session]);

  useEffect(() => {
    let live = true;
    (async () => {
      try {
        await api.pumpInbox(session);
        const loaded = await api.getLayout(session, DEVICE_CLASS);
        if (live) setLayout(loaded.document);
        await refreshCounts();
      } catch (e) {
        if (live) {
          setNotice(
            e instanceof ApiError && e.status === 401
              ? "Session expired — sign in again."
              : "Could not load the shell state.",
          );
          if (e instanceof ApiError && e.status === 401) onSignOut();
        }
      }
    })();
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const persist = useCallback(
    (next: LayoutDocument) => {
      setLayout(next);
      window.clearTimeout(saveTimer.current);
      // Layout changes persist immediately, debounced at most.
      saveTimer.current = window.setTimeout(() => {
        api.putLayout(session, DEVICE_CLASS, next).catch(() => {
          setNotice("Layout could not be saved; your arrangement is kept on screen.");
        });
      }, 250);
    },
    [session],
  );

  // Swap-by-default navigation (Shaw's directive, 2026-12-08,
  // ledger 215): an ordinary open — a rail pick, a pane row, a
  // link between items — replaces the focused pane's content.
  // One page at a time; the pane count never grows from an
  // ordinary click. This deliberately overrides the reference
  // shell model's pane-accumulating default (S26): Shaw hit
  // the pane-limit notice on his first exploration and ruled
  // the accumulation out. Panes survive only as the explicit,
  // deliberate secondary action in openSurfaceInPane below.
  const openSurface = useCallback(
    (pane: PaneState) => {
      if (!layout) return;
      // One item, one pane: focus the existing pane instead.
      if (pane.item_id) {
        const existing = layout.panes.findIndex((p) => p.item_id === pane.item_id);
        if (existing >= 0) {
          if (existing !== layout.focused) persist({ ...layout, focused: existing });
          return;
        }
      }
      const current = layout.panes[layout.focused];
      if (
        current &&
        current.surface === pane.surface &&
        current.arg === pane.arg &&
        current.item_id === pane.item_id
      ) {
        return; // Already showing exactly this — nothing to swap.
      }
      const nextPanes = [...layout.panes];
      nextPanes[layout.focused] = pane;
      persist({ panes: nextPanes, focused: layout.focused });
    },
    [layout, persist],
  );

  // The deliberate pane path: modifier-click, the context
  // menu's "Open in new pane", and the Mod+\ split. Only here
  // may the pane count grow — and only here can the pane-limit
  // notice appear.
  const openSurfaceInPane = useCallback(
    (pane: PaneState) => {
      if (!layout) return;
      // One item, one pane: focus the existing pane instead.
      if (pane.item_id) {
        const existing = layout.panes.findIndex((p) => p.item_id === pane.item_id);
        if (existing >= 0) {
          persist({ ...layout, focused: existing });
          return;
        }
      }
      const nextPanes = [...layout.panes];
      if (nextPanes.length >= MAX_PANES) {
        // At the recorded pane bound: replace the
        // least-recently-used pane (the first unfocused one) and
        // tell the member — never a silent refusal.
        const replaceAt = nextPanes.findIndex((_, i) => i !== layout.focused);
        nextPanes[replaceAt] = pane;
        persist({ panes: nextPanes, focused: replaceAt });
        setNotice("Pane limit reached; the least recently used pane was replaced.");
        return;
      }
      nextPanes.push(pane);
      persist({ panes: nextPanes, focused: nextPanes.length - 1 });
    },
    [layout, persist],
  );

  // Navigation as the rail and the pane rows invoke it: a
  // modifier-click is the deliberate pane open; a plain click
  // swaps. A right-click offers the same choice as a menu.
  const openFromNav = useCallback(
    (pane: PaneState, e?: React.MouseEvent) => {
      if (e && (e.metaKey || e.ctrlKey)) openSurfaceInPane(pane);
      else openSurface(pane);
    },
    [openSurface, openSurfaceInPane],
  );

  const [ctxMenu, setCtxMenu] = useState<{
    x: number;
    y: number;
    pane: PaneState;
  } | null>(null);

  const openContextMenu = useCallback((pane: PaneState, e: React.MouseEvent) => {
    e.preventDefault();
    setCtxMenu({ x: e.clientX, y: e.clientY, pane });
  }, []);

  const closePane = useCallback(
    (index: number) => {
      if (!layout || layout.panes.length <= 1) return;
      const panes = layout.panes.filter((_, i) => i !== index);
      persist({
        panes,
        focused: Math.min(layout.focused, panes.length - 1),
      });
    },
    [layout, persist],
  );

  // The keyboard contract: overlays first, then text entry, then
  // the focused surface, then shell-global bindings.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOverlay((o) => (o === "commands" ? "none" : "commands"));
        return;
      }
      if (e.key === "Escape") {
        if (gPending.current) {
          gPending.current = 0;
          return;
        }
        if (ctxMenu) {
          setCtxMenu(null);
          return;
        }
        if (overlay !== "none") {
          setOverlay("none");
          return;
        }
        return;
      }
      if (overlay !== "none") return;
      if (isTypingTarget(e.target)) return;
      if (mod && e.key === "\\") {
        // The split shortcut is a deliberate pane open — one
        // of the three opt-in paths (ledger 215).
        e.preventDefault();
        openSurfaceInPane({ surface: "inbox", arg: "default" });
        return;
      }
      if (mod && e.shiftKey && e.key.toLowerCase() === "w") {
        e.preventDefault();
        if (layout) closePane(layout.focused);
        return;
      }
      if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        e.preventDefault();
        if (layout) {
          const delta = e.key === "ArrowRight" ? 1 : -1;
          const focused =
            (layout.focused + delta + layout.panes.length) % layout.panes.length;
          persist({ ...layout, focused });
        }
        return;
      }
      if (gPending.current && Date.now() - gPending.current <= GO_SEQUENCE_WINDOW_MS) {
        gPending.current = 0;
        if (e.key === "?") {
          setOverlay("keymap");
          return;
        }
        const dest = goToFor(e.key);
        if (dest) {
          e.preventDefault();
          openSurface({ surface: dest.surface, arg: dest.arg });
        }
        return;
      }
      if (e.key === "g" && !mod && !e.altKey) {
        gPending.current = Date.now();
        return;
      }
      // Surface bindings (the inbox handles its own keys inside
      // its pane; nothing shell-global remains).
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [layout, overlay, persist, closePane, openSurface, openSurfaceInPane, ctxMenu]);

  if (!layout) {
    return (
      <div className="shell">
        <p className="notice">{notice ?? "Restoring your layout…"}</p>
      </div>
    );
  }

  const activeSurface = layout.panes[layout.focused]?.surface;
  const workspaceName =
    localStorage.getItem("intendant.workspaceName") || "Workspace";
  const railItems: RailItem[] = SHELL_SURFACES.map((s) => ({
    id: s.surface,
    label: s.label,
    icon: s.icon,
    dot: s.surface === "inbox" && (counts["default"] ?? 0) > 0,
  }));
  const railFoot: RailItem[] = [
    { id: "commands", label: "Command menu", icon: "terminal" },
    { id: "keymap", label: "Keymap", icon: "help" },
  ];
  const onRailSelect = (id: string, e?: React.MouseEvent) => {
    if (id === "commands") return setOverlay("commands");
    if (id === "keymap") return setOverlay("keymap");
    const target = SHELL_SURFACES.find((s) => s.surface === id);
    if (target) openFromNav({ surface: target.surface, arg: target.arg }, e);
  };

  const onRailContext = (id: string, e: React.MouseEvent) => {
    const target = SHELL_SURFACES.find((s) => s.surface === id);
    if (target) openContextMenu({ surface: target.surface, arg: target.arg }, e);
  };

  return (
    <div className="shell cmp-shell">
<div className="cmp-rail-column">
        <button
          type="button"
          className="cmp-rail-create"
          aria-label="Create"
          onClick={() => setCreateOpen(true)}
        >
          <Icon name="plus" size={18} />
          <span className="cmp-rail-tip" role="tooltip">
            Create
          </span>
        </button>
        <IconRail
          items={railItems}
          footItems={railFoot}
          activeId={activeSurface}
          onSelect={onRailSelect}
          onContextMenuItem={onRailContext}
        />
      </div>
      <aside className="cmp-shell-sidebar">
        <WorkspaceSwitcher name={workspaceName} />
        <SurfacePane
          session={session}
          surface={activeSurface ?? "inbox"}
          arg={layout.panes[layout.focused]?.arg}
          counts={counts}
          open={openFromNav}
          openContext={openContextMenu}
          onCreate={() => setCreateOpen(true)}
        />
        <div className="cmp-shell-foot">
          <label className="theme-picker">
            Theme
            <select
              value={
                localStorage.getItem("intendant.theme") === "light"
                  ? "light"
                  : localStorage.getItem("intendant.theme") === "dark"
                    ? "dark"
                    : "device"
              }
              onChange={(e) => chooseTheme(e.target.value as ThemePref)}
            >
              <option value="device">Follow device</option>
              <option value="light">Light</option>
              <option value="dark">Dark</option>
            </select>
          </label>
          <span className="theme-now">now: {theme}</span>
          <button type="button" className="cmp-side-row" onClick={onSignOut}>
            Sign out
          </button>
        </div>
      </aside>
      <main className="panes">
        {notice && (
          <div className="notice-bar" role="status">
            {notice}
            <button onClick={() => setNotice(null)}>Dismiss</button>
          </div>
        )}
        <div className="pane-row">
          {layout.panes.map((pane, i) => (
            <section
              key={`${i}:${pane.surface}:${pane.arg ?? ""}:${pane.item_id ?? ""}`}
              className={i === layout.focused ? "pane focused" : "pane"}
              onClick={() => {
                if (layout.focused !== i) persist({ ...layout, focused: i });
              }}
            >
              <TopBar
                title={paneTitle(pane)}
                actions={
                  layout.panes.length > 1 ? (
                    <button
                      type="button"
                      className="cmp-kebab"
                      onClick={(e) => {
                        e.stopPropagation();
                        closePane(i);
                      }}
                      aria-label="Close pane"
                    >
                      <Icon name="x" size={15} />
                    </button>
                  ) : undefined
                }
              />
              <PaneBody
                session={session}
                pane={pane}
                active={i === layout.focused}
                openSurface={openSurface}
                onInboxChanged={refreshCounts}
              />
            </section>
          ))}
        </div>
      </main>
      {overlay === "commands" && (
        <CommandMenu
          session={session}
          close={() => setOverlay("none")}
          openSurface={(p) => {
            setOverlay("none");
            openSurface(p);
          }}
        />
      )}
      {overlay === "keymap" && <KeymapOverlay close={() => setOverlay("none")} />}
      {ctxMenu && (
        <>
          <div
            className="cmp-context-backdrop"
            onClick={() => setCtxMenu(null)}
            onContextMenu={(e) => {
              e.preventDefault();
              setCtxMenu(null);
            }}
          />
          <div
            className="cmp-context-menu"
            role="menu"
            style={{ left: ctxMenu.x, top: ctxMenu.y }}
          >
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                openSurfaceInPane(ctxMenu.pane);
                setCtxMenu(null);
              }}
            >
              Open in new pane
            </button>
          </div>
        </>
      )}
      <CreateMenuModal
        open={createOpen}
        types={SHELL_CREATE_TYPES}
        onClose={() => setCreateOpen(false)}
        onPick={(type) => {
          setCreateOpen(false);
          const target = CREATE_SURFACE[type.id];
          if (target) openSurface(target);
        }}
      />
    </div>
  );
}


// ---------------------------------------------------------------
// The pane beside the rail (card 2, Stage 1.1): its content is
// a product of the selected rail surface — the surface's own
// structure, never the surface list the rail already shows.
// Surfaces with no secondary structure (Search: one search
// box; Imports: one staging workflow) render nothing here —
// the pane collapses rather than repeat the navigation.
// Every list comes from the API under the member's own
// context, so permission filtering has already happened
// before anything is counted or grouped (the standing rule).
// ---------------------------------------------------------------

const INBOX_PANE_VIEWS: { id: string; label: string; icon: IconName }[] = [
  { id: "default", label: "Default", icon: "inbox" },
  { id: "signal", label: "Signal", icon: "spark" },
  { id: "noise", label: "Noise", icon: "bell" },
  { id: "snoozed", label: "Snoozed", icon: "help" },
  { id: "done", label: "Done", icon: "check" },
];

async function surfacePaneGroups(
  session: Session,
  surface: string,
): Promise<SidebarGroup[]> {
  try {
    switch (surface) {
      case "messages": {
        const result = await api.messagingSpaces(session);
        const row = (s: SpaceView) => ({
          id: s.id,
          label: s.name || "Untitled",
          icon: "chat" as IconName,
          badge: s.unread_count ?? 0,
        });
        const groups: SidebarGroup[] = [
          {
            title: "Channels",
            items: result.spaces
              .filter((s) => s.kind === "Channel" || s.kind === "GroupConversation")
              .map(row),
            emptyText: "No conversations yet",
          },
          {
            title: "Direct messages",
            items: result.spaces.filter((s) => s.kind === "DirectMessage").map(row),
            emptyText: "No conversations yet",
          },
        ];
        const agents = result.spaces.filter((s) => s.kind === "AgentConversation");
        if (agents.length > 0) {
          groups.push({ title: "Agents", items: agents.map(row) });
        }
        return groups;
      }
      case "mail": {
        const [conns, threads, drafts] = await Promise.all([
          api.providerConnections(session),
          api.mailThreads(session),
          api.mailDrafts(session),
        ]);
        return [
          {
            title: "Accounts",
            items: conns.connections
              .filter((c) => c.kind === "mail")
              .map((c) => ({
                id: c.id,
                label: c.external_account,
                icon: "mail" as IconName,
              })),
            emptyText: "No accounts connected",
          },
          {
            title: "Folders",
            items: [
              {
                id: "threads",
                label: "Threads",
                icon: "mail" as IconName,
                badge: threads.threads.length,
              },
              {
                id: "drafts",
                label: "Drafts",
                icon: "document" as IconName,
                badge: drafts.drafts.length,
              },
            ],
          },
        ];
      }
      case "files": {
        const result = await api.files(session);
        return [
          {
            items: result.files.map((f) => ({
              id: f.item_id,
              label: f.name,
              icon: "document" as IconName,
            })),
            emptyText: "No files yet",
          },
        ];
      }
      case "tasks": {
        const result = await api.projects(session);
        return [
          {
            title: "Views",
            items: [
              { id: "all", label: "All tasks" },
              { id: "list", label: "List" },
              { id: "board", label: "Board" },
              { id: "timeline", label: "Timeline" },
            ],
          },
          {
            title: "Projects",
            items: result.projects.map((p) => ({ id: `project:${p.id}`, label: p.name })),
            emptyText: "No projects yet",
          },
        ];
      }
      case "documents": {
        const result = await api.documents(session);
        return [
          {
            items: result.documents.map((d) => ({
              id: d.id,
              label: d.name || "(untitled)",
              icon: "document" as IconName,
            })),
            emptyText: "No documents yet",
          },
        ];
      }
      case "calendar": {
        const result = await api.providerConnections(session);
        return [
          {
            title: "Calendars",
            items: result.connections
              .filter((c) => c.kind === "calendar")
              .map((c) => ({
                id: c.id,
                label: c.external_account,
                icon: "calendar" as IconName,
              })),
            emptyText: "No calendars connected",
          },
        ];
      }
      case "databases": {
        const result = await api.databases(session);
        return [
          {
            items: result.databases.map((d) => ({
              id: d.id,
              label: d.name,
              icon: "database" as IconName,
            })),
            emptyText: "No databases yet",
          },
        ];
      }
      case "crm": {
        const [companies, contacts, queue] = await Promise.all([
          api.crmCompanies(session),
          api.crmContacts(session),
          api.crmEnrichmentQueue(session),
        ]);
        return [
          {
            title: "Objects",
            items: [
              {
                id: "companies",
                label: "Companies",
                icon: "building" as IconName,
                badge: companies.companies.length,
              },
              {
                id: "contacts",
                label: "Contacts",
                icon: "user" as IconName,
                badge: contacts.contacts.length,
              },
              {
                id: "enrichment",
                label: "Enrichment queue",
                icon: "spark" as IconName,
                badge: queue.offers.length,
              },
            ],
          },
        ];
      }
      case "export": {
        const result = await api.exports(session);
        return [
          {
            title: "Exports",
            items: result.exports.map((x) => ({
              id: x.item_id,
              label: `${x.state} · ${new Date(x.as_of).toLocaleDateString()}`,
              icon: "export" as IconName,
            })),
            emptyText: "No exports yet",
          },
        ];
      }
      default:
        return [];
    }
  } catch {
    // A failed list leaves the pane empty, never an error
    // wall: the surface itself reports its own load failures.
    return [];
  }
}

function SurfacePane({
  session,
  surface,
  arg,
  counts,
  open,
  openContext,
  onCreate,
}: {
  session: Session;
  surface: string;
  arg?: string;
  counts: Record<string, number>;
  open: (p: PaneState, e?: React.MouseEvent) => void;
  openContext: (p: PaneState, e: React.MouseEvent) => void;
  onCreate: () => void;
}) {
  const [groups, setGroups] = useState<SidebarGroup[] | null>(null);

  useEffect(() => {
    let live = true;
    setGroups(null);
    (async () => {
      const built = await surfacePaneGroups(session, surface);
      if (live) setGroups(built);
    })();
    return () => {
      live = false;
    };
  }, [session, surface]);

  // No secondary structure: the pane collapses to nothing.
  if (surface === "search" || surface === "imports") return null;

  const meta = SHELL_SURFACES.find((s) => s.surface === surface);
  const title = meta?.label ?? surface;

  let paneGroups: SidebarGroup[];
  let activeId: string | undefined;
  if (surface === "inbox") {
    // The inbox's structure is its triage views; the counts
    // are already the shell's own, refreshed on every change.
    paneGroups = [
      {
        items: INBOX_PANE_VIEWS.map((v) => ({ ...v, badge: counts[v.id] ?? 0 })),
      },
    ];
    activeId = arg ?? "default";
  } else {
    paneGroups = groups ?? [];
    activeId =
      arg ?? (surface === "tasks" ? "all" : surface === "crm" ? "companies" : undefined);
  }

  // The head row and groups are the pane sidebar's own
  // parts (card 2), composed directly here as the Stage 1
  // shell composed its primitives: the aside supplies the
  // column's surface and padding, so the library component's
  // outer wrapper is not nested inside it.
  return (
    <>
      <div className="cmp-pane-head-row">
        <span className="cmp-pane-title">
          {title}
          <Icon name="chevron-down" size={14} />
        </span>
        {surface !== "export" && (
          <CreateAffordance variant="split" label="New" onCreate={onCreate} />
        )}
      </div>
      <SidebarGroups
        groups={paneGroups}
        activeId={activeId}
        onSelect={(id, e) => open({ surface, arg: id }, e)}
        onContextMenuItem={(id, e) => openContext({ surface, arg: id }, e)}
      />
    </>
  );
}

function paneTitle(pane: PaneState): string {
  if (pane.item_id) return "Item";
  switch (pane.surface) {
    case "inbox":
      return pane.arg === "signal" ? "Email — Signal" : "Inbox";
    case "files":
      return "Files";
    case "search":
      return "Search";
    default:
      return pane.surface.charAt(0).toUpperCase() + pane.surface.slice(1);
  }
}

function PaneBody({
  session,
  pane,
  active,
  openSurface,
  onInboxChanged,
}: {
  session: Session;
  pane: PaneState;
  active: boolean;
  openSurface: (p: PaneState) => void;
  onInboxChanged: () => void;
}) {
  if (pane.item_id) {
    return (
      <div className="surface">
        <h2>Item</h2>
        <p className="muted">Item surface — its owning surface renders here in full.</p>
        <p className="mono">{pane.item_id}</p>
      </div>
    );
  }
  switch (pane.surface) {
    case "inbox":
      return (
        <InboxPane
          session={session}
          initialView={pane.arg === "signal" ? "signal" : "default"}
          active={active}
          openSurface={openSurface}
          onChanged={onInboxChanged}
        />
      );
    case "files":
      return <FilesPane session={session} initialFileId={pane.arg} />;
    case "tasks":
      return <TasksPane session={session} initialArg={pane.arg} />;
    case "documents":
      return <DocumentsPane session={session} initialDocumentId={pane.arg} />;
    case "messages":
      return <MessagesPane session={session} initialSpaceId={pane.arg} />;
    case "databases":
      return <DatabasesPane session={session} initialDatabaseId={pane.arg} />;
    case "mail":
      return <MailPane session={session} />;
    case "calendar":
      return <CalendarPane session={session} />;
    case "crm":
      return <CrmPane session={session} initialSection={pane.arg} />;
    case "imports":
      return <ImportsPane session={session} />;
    case "export":
      return <ExportPane session={session} />;
    case "search":
      return <SearchPane session={session} openSurface={openSurface} />;
    default:
      return (
        <div className="surface">
          <h2>{paneTitle(pane)}</h2>
          <p className="muted">
            This destination's surface lands with its owning milestone. The destination,
            its go-to letter, and its pane are live now.
          </p>
        </div>
      );
  }
}

function InboxPane({
  session,
  initialView,
  active,
  openSurface,
  onChanged,
}: {
  session: Session;
  initialView: string;
  active: boolean;
  openSurface: (p: PaneState) => void;
  onChanged: () => void;
}) {
  const [view, setView] = useState(initialView);
  const [entries, setEntries] = useState<InboxEntryView[]>([]);
  const [selected, setSelected] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const result = await api.inboxList(session, view);
      setEntries(result.entries);
      setSelected(0);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed to load");
    }
  }, [session, view]);

  useEffect(() => {
    load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
      onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : "action failed");
    }
  };

  useEffect(() => {
    if (!active) return;
    const onKey = (e: KeyboardEvent) => {
      if (isTypingTarget(e.target)) return;
      if (e.key === "j") {
        setSelected((s) => Math.min(s + 1, entries.length - 1));
      } else if (e.key === "k") {
        setSelected((s) => Math.max(s - 1, 0));
      } else if (e.key === "e") {
        const entry = entries[selected];
        if (entry) act(() => api.inboxDone(session, entry.id));
      } else if (e.key === "s") {
        const entry = entries[selected];
        if (entry) {
          const tomorrow = Date.now() + 24 * 3600 * 1000;
          act(() => api.inboxSnooze(session, entry.id, tomorrow));
        }
      } else if (e.key === "Enter") {
        const entry = entries[selected];
        if (entry) openSurface({ surface: "item", item_id: entry.target_item_id });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, entries, selected, session]);

  return (
    <div className="surface">
      <div className="tabs">
        {["default", "signal", "noise", "snoozed", "done"].map((v) => (
          <button key={v} className={v === view ? "tab active" : "tab"} onClick={() => setView(v)}>
            {v}
          </button>
        ))}
        <button className="tab" onClick={load}>
          Refresh
        </button>
      </div>
      {error && <p className="error">{error}</p>}
      {entries.length === 0 && <p className="muted">Nothing here.</p>}
      <ul className="entries">
        {entries.map((entry, i) => (
          <li
            key={entry.id}
            className={i === selected ? "entry selected" : "entry"}
            onClick={() => setSelected(i)}
          >
            <div className="entry-main">
              <span className={entry.seen === "Unseen" ? "unseen" : undefined}>
                {entry.target_title ?? "(untitled)"}
              </span>
              <span className="muted">
                {entry.target_type} · {entry.reasons.join(", ")} · {entry.classification}
              </span>
            </div>
            <div className="entry-actions">
              {view !== "done" && (
                <button onClick={() => act(() => api.inboxDone(session, entry.id))}>
                  Done
                </button>
              )}
              {view === "default" && (
                <button
                  onClick={() =>
                    act(() => api.inboxSnooze(session, entry.id, Date.now() + 24 * 3600 * 1000))
                  }
                >
                  Snooze
                </button>
              )}
              {(view === "done" || view === "snoozed") && (
                <button onClick={() => act(() => api.inboxReopen(session, entry.id))}>
                  Reopen
                </button>
              )}
              <button
                onClick={() =>
                  openSurface({ surface: "item", item_id: entry.target_item_id })
                }
              >
                Open
              </button>
            </div>
          </li>
        ))}
      </ul>
      <p className="muted hint">Keys: j/k move · e done · s snooze · Enter open</p>
    </div>
  );
}

function FilesPane({
  session,
  initialFileId,
}: {
  session: Session;
  initialFileId?: string;
}) {
  const [files, setFiles] = useState<
    { item_id: string; name: string; size: number; state: string; content_type: string }[]
  >([]);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      const result = await api.files(session);
      setFiles(result.files);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  }, [session]);
  useEffect(() => {
    load();
  }, [load]);
  const onUpload = async (file: File | undefined) => {
    if (!file) return;
    const buffer = await file.arrayBuffer();
    let binary = "";
    const bytes = new Uint8Array(buffer);
    for (let i = 0; i < bytes.length; i += 8192) {
      binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
    }
    try {
      await api.uploadFile(session, file.name, file.type || "application/octet-stream", btoa(binary));
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "upload failed");
    }
  };
  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <label className="upload">
        Upload a file
        <input type="file" onChange={(e) => onUpload(e.target.files?.[0])} />
      </label>
      {files.length === 0 && <p className="muted">No files yet.</p>}
      <ul className="entries">
        {files.map((f) => (
          <li
            key={f.item_id}
            className={f.item_id === initialFileId ? "entry selected" : "entry"}
          >
            <div className="entry-main">
              <span>{f.name}</span>
              <span className="muted">
                {f.content_type} · {f.size} bytes · {f.state}
              </span>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}


function DocumentsPane({
  session,
  initialDocumentId,
}: {
  session: Session;
  initialDocumentId?: string;
}) {
  const [documents, setDocuments] = useState<
    { id: string; name: string; body_text: string }[]
  >([]);
  const [openId, setOpenId] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [comment, setComment] = useState("");
  const [comments, setComments] = useState<{ id: string; text: string }[]>([]);
  const [notice, setNotice] = useState<string | null>(null);

  const load = async () => {
    try {
      const result = await api.documents(session);
      setDocuments(result.documents);
    } catch {
      setNotice("Could not load documents.");
    }
  };
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const open = async (id: string) => {
    const read = await api.getDocument(session, id);
    setOpenId(id);
    setDraft(read.document.body_text);
    const list = await api.documentComments(session, id);
    setComments(list.comments);
  };

  // The pane beside the rail names the document to open
  // (Stage 1.1); open it once the list has loaded.
  const openedFromPane = useRef<string | null>(null);
  useEffect(() => {
    if (
      initialDocumentId &&
      openedFromPane.current !== initialDocumentId &&
      documents.some((d) => d.id === initialDocumentId)
    ) {
      openedFromPane.current = initialDocumentId;
      void open(initialDocumentId);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [documents, initialDocumentId]);

  const create = async () => {
    const created = await api.createDocument(session, "", "Untitled body");
    await load();
    await open(created.id);
  };

  const save = async () => {
    if (!openId) return;
    await api.editDocument(session, openId, draft);
    await load();
  };

  const addComment = async () => {
    if (!openId || !comment.trim()) return;
    await api.addDocumentComment(session, openId, comment.trim());
    setComment("");
    const list = await api.documentComments(session, openId);
    setComments(list.comments);
  };

  return (
    <div className="surface">
      <h2>Documents</h2>
      {notice && <p className="notice">{notice}</p>}
      <button className="nav" onClick={() => void create()}>
        New document
      </button>
      <ul className="entries">
        {documents.map((entry) => (
          <li key={entry.id} className="entry">
            <button className="nav" onClick={() => void open(entry.id)}>
              <span>{entry.name || "(untitled)"}</span>
            </button>
          </li>
        ))}
      </ul>
      {openId && (
        <div>
          <textarea
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            rows={12}
            cols={60}
          />
          <button className="nav" onClick={() => void save()}>
            Save body
          </button>
          <h3>Discussion</h3>
          <ul className="entries">
            {comments.map((c) => (
              <li key={c.id} className="entry">
                <span>{c.text}</span>
              </li>
            ))}
          </ul>
          <input
            value={comment}
            onChange={(e) => setComment(e.target.value)}
            placeholder="Add a document-level comment"
          />
          <button className="nav" onClick={() => void addComment()}>
            Comment
          </button>
        </div>
      )}
    </div>
  );
}


function DatabasesPane({
  session,
  initialDatabaseId,
}: {
  session: Session;
  initialDatabaseId?: string;
}) {
  const [databaseId, setDatabaseId] = useState<string | null>(null);
  const [data, setData] = useState<DatabaseView | null>(null);
  const [name, setName] = useState("");
  const [rowLabel, setRowLabel] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(
    async (id: string) => {
      try {
        setData(await api.getDatabase(session, id));
        setError(null);
      } catch (e) {
        setError(String(e));
      }
    },
    [session],
  );

  // The pane beside the rail names the database to open
  // (Stage 1.1), from the list endpoint added in the same
  // pass.
  useEffect(() => {
    if (initialDatabaseId) {
      setDatabaseId(initialDatabaseId);
      void load(initialDatabaseId);
    }
  }, [initialDatabaseId, load]);

  const create = async () => {
    if (!name.trim()) return;
    try {
      const created = await api.createDatabase(session, name.trim());
      setDatabaseId(created.id);
      await load(created.id);
    } catch (e) {
      setError(String(e));
    }
  };

  const addRow = async () => {
    if (!databaseId || !data || !rowLabel.trim()) return;
    const labelField = data.fields.find((f) => f.id === data.database.label_field_id);
    if (!labelField) return;
    try {
      await api.addDatabaseRow(session, databaseId, [
        { field_id: labelField.id, value: { type: "Text", value: rowLabel.trim() } },
      ]);
      setRowLabel("");
      await load(databaseId);
    } catch (e) {
      setError(String(e));
    }
  };

  const columns = (data?.fields ?? []).filter((f) => !f.system);
  return (
    <div className="surface">
      <h2>Databases</h2>
      {error && <p className="error">{error}</p>}
      {!data && (
        <div className="row">
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void create();
            }}
            placeholder="New database name"
          />
          <button className="nav" onClick={() => void create()}>
            Create database
          </button>
        </div>
      )}
      {data && (
        <>
          <h3>{data.database.name}</h3>
          <table>
            <thead>
              <tr>
                {columns.map((f) => (
                  <th key={f.id}>{f.label}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((row) => (
                <tr key={row.id}>
                  {columns.map((f) => {
                    const cell = row.values[f.id];
                    return <td key={f.id}>{cell ? String(cell.value ?? "") : ""}</td>;
                  })}
                </tr>
              ))}
            </tbody>
          </table>
          <div className="row">
            <input
              value={rowLabel}
              onChange={(e) => setRowLabel(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void addRow();
              }}
              placeholder="New row label"
            />
            <button className="nav" onClick={() => void addRow()}>
              Add row
            </button>
          </div>
        </>
      )}
    </div>
  );
}

function TasksPane({
  session,
  initialArg,
}: {
  session: Session;
  initialArg?: string;
}) {
  const [groups, setGroups] = useState<
    {
      label: string;
      tasks: {
        id: string;
        title: string;
        status: string;
        priority: string | null;
        project_id: string | null;
      }[];
    }[]
  >([]);
  const [projects, setProjects] = useState<{ id: string; name: string; status: string }[]>([]);
  // The pane beside the rail steers this surface (Stage 1.1):
  // a view name picks the form, "project:<id>" filters to one
  // project, anything else is the plain all-tasks list.
  const [form, setForm] = useState<"list" | "board" | "timeline">(
    initialArg === "board" || initialArg === "timeline" ? initialArg : "list",
  );
  const projectId = initialArg?.startsWith("project:")
    ? initialArg.slice("project:".length)
    : null;
  const [title, setTitle] = useState("");
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      const groupBy = form === "board" ? "status" : form === "timeline" ? "priority" : "none";
      const result = await api.tasks(session, "all", groupBy);
      setGroups(result.groups);
      const proj = await api.projects(session);
      setProjects(proj.projects);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  }, [session, form]);
  useEffect(() => {
    load();
  }, [load]);
  const create = async () => {
    if (!title.trim()) return;
    try {
      await api.createTask(session, title.trim());
      setTitle("");
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "create failed");
    }
  };
  const cycle = async (taskId: string, status: string) => {
    const order = ["Not Started", "In Progress", "In Review", "Completed", "Canceled"];
    const next = order[(order.indexOf(status) + 1) % order.length];
    try {
      await api.setTaskStatus(session, taskId, next);
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "status change failed");
    }
  };
  const visibleGroups = projectId
    ? groups
        .map((g) => ({
          ...g,
          tasks: g.tasks.filter((t) => t.project_id === projectId),
        }))
        .filter((g) => g.tasks.length > 0)
    : groups;
  const projectName = projectId
    ? (projects.find((p) => p.id === projectId)?.name ?? "the selected project")
    : null;
  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <div className="row">
        {(["list", "board", "timeline"] as const).map((f) => (
          <button key={f} className="nav" onClick={() => setForm(f)}>
            {f}
          </button>
        ))}
      </div>
      <div className="row">
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void create();
          }}
          placeholder="New task title"
        />
        <button className="nav" onClick={create}>
          Create task
        </button>
      </div>
      {projectName && <p className="muted">Showing tasks in {projectName}.</p>}
      {visibleGroups.map((g) => (
        <div key={g.label}>
          {form !== "list" && <h3>{g.label}</h3>}
          <ul className="entries">
            {g.tasks.map((task) => (
              <li key={task.id} className="entry">
                <div className="entry-main">
                  <span>{task.title}</span>
                  <span className="muted">
                    {task.status}
                    {task.priority ? ` · ${task.priority}` : " · priority unset"}
                  </span>
                </div>
                <button className="nav" onClick={() => cycle(task.id, task.status)}>
                  Advance
                </button>
              </li>
            ))}
          </ul>
        </div>
      ))}
      <h3>Projects</h3>
      <ul className="entries">
        {projects.map((proj) => (
          <li key={proj.id} className="entry">
            <div className="entry-main">
              <span>{proj.name}</span>
              <span className="muted">{proj.status}</span>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}

function SearchPane({
  session,
  openSurface,
}: {
  session: Session;
  openSurface: (p: PaneState) => void;
}) {
  const [text, setText] = useState("");
  const [results, setResults] = useState<
    { item_id: string; title: string; item_type: string; snippet: string | null; related: boolean }[]
  >([]);
  const [error, setError] = useState<string | null>(null);
  const run = async () => {
    try {
      const result = await api.search(session, text);
      setResults(result.results);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : "search failed");
    }
  };
  return (
    <div className="surface">
      <div className="search-box">
        <input
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") run();
          }}
          placeholder="Search — try type:Task or a title word"
        />
        <button onClick={run}>Search</button>
      </div>
      {error && <p className="error">{error}</p>}
      <ul className="entries">
        {results.map((r) => (
          <li key={r.item_id} className="entry">
            <div className="entry-main">
              <span>{r.title}</span>
              <span className="muted">
                {r.item_type}
                {r.related ? " · related" : ""}
                {r.snippet ? ` — ${r.snippet}` : ""}
              </span>
            </div>
            <button onClick={() => openSurface({ surface: "item", item_id: r.item_id })}>
              Open
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}

function CommandMenu({
  session,
  close,
  openSurface,
}: {
  session: Session;
  close: () => void;
  openSurface: (p: PaneState) => void;
}) {
  const [filter, setFilter] = useState("");
  const [menu, setMenu] = useState<{
    commands: { id: string; label: string; enabled: boolean }[];
    recent: { item_id: string; title: string; item_type: string }[];
    people: { user_id: string; display_name: string; email: string }[];
  } | null>(null);
  useEffect(() => {
    let live = true;
    api.commands(session, filter).then((m) => {
      if (live) setMenu(m);
    });
    return () => {
      live = false;
    };
  }, [session, filter]);
  return (
    <div className="overlay" onClick={close}>
      <div className="menu" onClick={(e) => e.stopPropagation()}>
        <input
          autoFocus
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Type a command or search…"
        />
        {menu && (
          <>
            <h3>Commands</h3>
            <ul>
              {menu.commands.map((c) => (
                <li key={c.id}>
                  <button
                    disabled={!c.enabled}
                    onClick={() => {
                      if (c.id.startsWith("create-")) {
                        const type =
                          c.id === "create-task"
                            ? "Task"
                            : c.id === "create-document"
                              ? "Document"
                              : "Document";
                        api
                          .createItem(session, type, `Untitled ${type.toLowerCase()}`)
                          .then((item) => openSurface({ surface: "item", item_id: item.id }));
                      } else {
                        close();
                      }
                    }}
                  >
                    {c.label}
                  </button>
                </li>
              ))}
            </ul>
            {menu.recent.length > 0 && (
              <>
                <h3>Recent</h3>
                <ul>
                  {menu.recent.map((r) => (
                    <li key={r.item_id}>
                      <button
                        onClick={() => openSurface({ surface: "item", item_id: r.item_id })}
                      >
                        {r.title} <span className="muted">{r.item_type}</span>
                      </button>
                    </li>
                  ))}
                </ul>
              </>
            )}
            {menu.people.length > 0 && (
              <>
                <h3>People</h3>
                <ul>
                  {menu.people.map((p) => (
                    <li key={p.user_id}>
                      {p.display_name} <span className="muted">{p.email}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </>
        )}
      </div>
    </div>
  );
}

function KeymapOverlay({ close }: { close: () => void }) {
  return (
    <div className="overlay" onClick={close}>
      <div className="menu keymap" onClick={(e) => e.stopPropagation()}>
        <h3>Go to (g, then a letter)</h3>
        <ul>
          {GO_TO.map((d) => (
            <li key={d.letter}>
              <kbd>g {d.letter}</kbd> {d.label}
            </li>
          ))}
        </ul>
        <h3>Shell</h3>
        <ul>
          {SHELL_BINDINGS.map((b) => (
            <li key={b.keys}>
              <kbd>{b.keys}</kbd> {b.action}
            </li>
          ))}
        </ul>
        <h3>Inbox</h3>
        <ul>
          {INBOX_BINDINGS.map((b) => (
            <li key={b.keys}>
              <kbd>{b.keys}</kbd> {b.action}
            </li>
          ))}
        </ul>
        <p className="muted">The keymap is fixed; there is no remapping.</p>
        <button onClick={close}>Close</button>
      </div>
    </div>
  );
}

function MessagesPane({
  session,
  initialSpaceId,
}: {
  session: Session;
  initialSpaceId?: string;
}) {
  const [spaces, setSpaces] = useState<SpaceView[]>([]);
  const [directory, setDirectory] = useState<SpaceView[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [messages, setMessages] = useState<MessageView[]>([]);
  const [draft, setDraft] = useState("");
  const [channelName, setChannelName] = useState("");
  const [thread, setThread] = useState<{ root: MessageView; replies: MessageReplyView[] } | null>(
    null,
  );
  const [notice, setNotice] = useState<string | null>(null);

  const loadSpaces = useCallback(async () => {
    try {
      const [mine, all] = await Promise.all([
        api.messagingSpaces(session),
        api.messagingDirectory(session),
      ]);
      setSpaces(mine.spaces);
      setDirectory(all.spaces);
      if (!selected && mine.spaces.length > 0) {
        // The pane beside the rail names the space to open
        // (Stage 1.1); without one, the first space stands.
        const preferred =
          initialSpaceId && mine.spaces.some((s) => s.id === initialSpaceId)
            ? initialSpaceId
            : mine.spaces[0].id;
        setSelected(preferred);
      }
    } catch {
      setNotice("Could not load spaces.");
    }
  }, [session, selected, initialSpaceId]);

  const loadMessages = useCallback(async () => {
    if (!selected) return;
    try {
      const result = await api.spaceMessages(session, selected);
      setMessages(result.messages);
    } catch {
      setNotice("Could not load messages.");
    }
  }, [session, selected]);

  useEffect(() => {
    void loadSpaces();
  }, [loadSpaces]);
  useEffect(() => {
    void loadMessages();
  }, [loadMessages]);

  const send = async () => {
    if (!selected || !draft.trim()) return;
    try {
      await api.sendMessage(session, selected, draft);
      setDraft("");
      await loadMessages();
      await api.markSpaceRead(session, selected);
    } catch {
      setNotice("Message was not sent.");
    }
  };

  const openThread = async (message: MessageView) => {
    try {
      setThread(await api.messageThread(session, message.id));
    } catch {
      setNotice("Could not open the thread.");
    }
  };

  const createChannel = async () => {
    if (!channelName.trim()) return;
    await api.createChannel(session, channelName.trim(), "team");
    setChannelName("");
    await loadSpaces();
  };

  return (
    <div className="surface">
      <h2>Messages</h2>
      {notice && <p className="notice">{notice}</p>}
      <div className="row">
        <input
          value={channelName}
          onChange={(e) => setChannelName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void createChannel();
          }}
          placeholder="New channel name"
        />
        <button onClick={() => void createChannel()}>Create channel</button>
      </div>
      <ul className="list">
        {spaces.map((space) => (
          <li key={space.id}>
            <button className="nav" onClick={() => setSelected(space.id)}>
              {space.name}
              {space.archived ? " (archived)" : ""}
              {(space.unread_count ?? 0) > 0 && (
                <span className="badge">{space.unread_count}</span>
              )}
            </button>
          </li>
        ))}
      </ul>
      {directory.filter((d) => !spaces.some((s) => s.id === d.id)).length > 0 && (
        <>
          <h3>Directory</h3>
          <ul className="list">
            {directory
              .filter((d) => !spaces.some((s) => s.id === d.id))
              .map((space) => (
                <li key={space.id}>
                  {space.name}{" "}
                  <button
                    onClick={async () => {
                      await api.joinSpace(session, space.id);
                      await loadSpaces();
                    }}
                  >
                    Join
                  </button>
                </li>
              ))}
          </ul>
        </>
      )}
      {selected && (
        <>
          <ul className="list">
            {messages.map((message) => (
              <li key={message.id}>
                <span className="mono">{message.author_id.slice(0, 8)}</span>{" "}
                {message.deleted ? <em>Message deleted</em> : message.text}
                {message.edited_at ? <span className="muted"> (edited)</span> : null}{" "}
                {message.reactions.map((r) => (
                  <button
                    key={r.symbol}
                    onClick={async () => {
                      await api.reactToMessage(session, message.id, r.symbol);
                      await loadMessages();
                    }}
                  >
                    {r.symbol} {r.count}
                  </button>
                ))}
                <button
                  onClick={async () => {
                    await api.reactToMessage(session, message.id, "👍");
                    await loadMessages();
                  }}
                >
                  👍
                </button>
                {message.reply_count > 0 && (
                  <button onClick={() => void openThread(message)}>
                    Thread ({message.reply_count}
                    {message.collapsed_count > 0
                      ? `, ${message.collapsed_count} more`
                      : ""}
                    )
                  </button>
                )}
              </li>
            ))}
          </ul>
          {thread && (
            <div>
              <h3>Thread</h3>
              <p>{thread.root.text}</p>
              <ul className="list">
                {thread.replies.map((reply) => (
                  <li key={reply.id}>{reply.text}</li>
                ))}
              </ul>
              <button onClick={() => setThread(null)}>Close thread</button>
            </div>
          )}
          <div className="row">
            <input
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              placeholder="Write a message (drafts stay on this device)"
              onKeyDown={(e) => {
                if (e.key === "Enter") void send();
              }}
            />
            <button onClick={() => void send()}>Send</button>
            <button
              onClick={async () => {
                await api.markSpaceRead(session, selected);
                await loadSpaces();
              }}
            >
              Mark read
            </button>
          </div>
        </>
      )}
    </div>
  );
}

function MailPane({ session }: { session: Session }) {
  const [connections, setConnections] = useState<ProviderConnectionView[]>([]);
  const [streams, setStreams] = useState<Record<string, SyncStreamView[]>>({});
  const [threads, setThreads] = useState<MailThreadView[]>([]);
  const [openThread, setOpenThread] = useState<{
    thread: MailThreadView["thread"];
    messages: MailMessageView[];
  } | null>(null);
  const [drafts, setDrafts] = useState<MailDraftView[]>([]);
  const [sensitivity, setSensitivity] = useState("conservative");
  const [account, setAccount] = useState("");
  const [to, setTo] = useState("");
  const [subject, setSubject] = useState("");
  const [bodyText, setBodyText] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [conns, threadList, draftList, sens] = await Promise.all([
        api.providerConnections(session),
        api.mailThreads(session),
        api.mailDrafts(session),
        api.classificationSensitivity(session),
      ]);
      setConnections(conns.connections);
      setThreads(threadList.threads);
      setDrafts(draftList.drafts);
      setSensitivity(sens.sensitivity);
      const streamMap: Record<string, SyncStreamView[]> = {};
      for (const conn of conns.connections) {
        const result = await api.connectionStreams(session, conn.id);
        streamMap[conn.id] = result.streams;
      }
      setStreams(streamMap);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  }, [session]);
  useEffect(() => {
    load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  const connect = () =>
    act(() =>
      api.connectProvider(session, {
        kind: "mail",
        account,
        scope: ["INBOX"],
        credential_ref: "vault:mail",
      }),
    );

  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <h3>Accounts</h3>
      {connections.length === 0 && <p className="muted">No provider accounts connected.</p>}
      <ul className="entries">
        {connections.map((conn) => (
          <li key={conn.id} className="entry">
            <div className="entry-main">
              <span>
                {conn.external_account} ({conn.kind})
              </span>
              <span className="muted">
                {conn.state}
                {conn.source_disconnected ? " · source disconnected" : ""}
                {conn.parse_failures > 0 ? ` · ${conn.parse_failures} unparseable` : ""}
              </span>
            </div>
            {(streams[conn.id] ?? []).map((stream) => (
              <div key={stream.id} className="entry-main">
                <span className="muted">
                  {stream.external_object_id}: {stream.state}
                  {stream.backfill_complete ? "" : " · backfill incomplete"}
                  {stream.last_error ? ` · last error: ${stream.last_error}` : ""}
                </span>
                <button onClick={() => act(() => api.runBackfill(session, stream.id))}>
                  Sync
                </button>
              </div>
            ))}
            {conn.state === "connected" && (
              <button onClick={() => act(() => api.disconnectProvider(session, conn.id))}>
                Disconnect
              </button>
            )}
          </li>
        ))}
      </ul>
      <div className="composer">
        <input
          placeholder="account email"
          value={account}
          onChange={(e) => setAccount(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void connect();
          }}
        />
        <button onClick={() => void connect()}>Connect mail account</button>
      </div>
      <h3>Threads</h3>
      {threads.length === 0 && <p className="muted">No mail threads yet.</p>}
      <ul className="entries">
        {threads.map((view) => (
          <li key={view.thread.item_id} className="entry">
            <div className="entry-main">
              <button
                className="linklike"
                onClick={() =>
                  act(async () => {
                    const result = await api.mailThread(session, view.thread.item_id);
                    setOpenThread(result);
                  })
                }
              >
                {view.thread.subject || "(no subject)"}
              </button>
              <span className="muted">
                {view.thread.folder}
                {view.sync_partial ? " · sync partial" : ""}
                {view.source_disconnected ? " · source disconnected" : ""}
              </span>
            </div>
          </li>
        ))}
      </ul>
      {openThread && (
        <div className="thread-read">
          <h4>{openThread.thread.subject}</h4>
          {openThread.messages.map((message) => (
            <div key={message.id} className="entry">
              <div className="entry-main">
                <span>{message.from}</span>
                <span className="muted">{message.direction}</span>
              </div>
              <p>{message.body}</p>
            </div>
          ))}
        </div>
      )}
      <h3>Drafts</h3>
      {drafts.map((draft) => (
        <div key={draft.id} className="entry">
          <div className="entry-main">
            <span>
              {draft.subject} → {draft.to.join(", ")}
            </span>
            <span className="muted">
              {draft.author_is_agent ? "agent-authored" : ""}
              {draft.last_send_error ? ` · last error: ${draft.last_send_error}` : ""}
              {draft.send_blocked ? " · send blocked: outcome unresolved" : ""}
            </span>
          </div>
          {draft.author_is_agent && (
            <button onClick={() => act(() => api.approveDraft(session, draft.id))}>
              Approve
            </button>
          )}
          <button onClick={() => act(() => api.sendDraft(session, draft.id))}>Send</button>
        </div>
      ))}
      <div className="composer">
        <input placeholder="to" value={to} onChange={(e) => setTo(e.target.value)} />
        <input
          placeholder="subject"
          value={subject}
          onChange={(e) => setSubject(e.target.value)}
        />
        <textarea
          placeholder="body"
          value={bodyText}
          onChange={(e) => setBodyText(e.target.value)}
        />
        <button
          disabled={connections.length === 0}
          onClick={() =>
            act(async () => {
              await api.createDraft(session, {
                connection_id: connections[0].id,
                to: to
                  .split(",")
                  .map((part) => part.trim())
                  .filter(Boolean),
                subject,
                body: bodyText,
              });
              setTo("");
              setSubject("");
              setBodyText("");
            })
          }
        >
          Save draft
        </button>
      </div>
      <h3>Classification</h3>
      <label className="theme-picker">
        Sensitivity
        <select
          value={sensitivity}
          onChange={(e) => act(() => api.setClassificationSensitivity(session, e.target.value))}
        >
          <option value="off">Off</option>
          <option value="conservative">Conservative</option>
          <option value="aggressive">Aggressive</option>
        </select>
      </label>
    </div>
  );
}

function CalendarPane({ session }: { session: Session }) {
  const [connections, setConnections] = useState<ProviderConnectionView[]>([]);
  const [events, setEvents] = useState<CalendarEventView[]>([]);
  const [links, setLinks] = useState<BookingLinkView[]>([]);
  const [slots, setSlots] = useState<Record<string, [number, number][]>>({});
  const [account, setAccount] = useState("");
  const [guestName, setGuestName] = useState("");
  const [guestEmail, setGuestEmail] = useState("");
  const [error, setError] = useState<string | null>(null);
  const now = Date.now();
  const dayStart = Math.floor(now / 86_400_000) * 86_400_000;

  const load = useCallback(async () => {
    try {
      const [conns, evts] = await Promise.all([
        api.providerConnections(session),
        api.calendarEvents(session, dayStart - 86_400_000, dayStart + 7 * 86_400_000),
      ]);
      setConnections(conns.connections.filter((c) => c.kind === "calendar"));
      setEvents(evts.events);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  }, [session, dayStart]);
  useEffect(() => {
    load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  const connect = () =>
    act(() =>
      api.connectProvider(session, {
        kind: "calendar",
        account,
        scope: ["CAL1"],
        credential_ref: "vault:cal",
      }),
    );

  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <h3>Calendars</h3>
      {connections.length === 0 && <p className="muted">No calendars connected.</p>}
      <ul className="entries">
        {connections.map((conn) => (
          <li key={conn.id} className="entry">
            <div className="entry-main">
              <span>{conn.external_account}</span>
              <span className="muted">
                {conn.state}
                {conn.source_disconnected ? " · source disconnected (booking paused)" : ""}
              </span>
            </div>
          </li>
        ))}
      </ul>
      <div className="composer">
        <input
          placeholder="account email"
          value={account}
          onChange={(e) => setAccount(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void connect();
          }}
        />
        <button onClick={() => void connect()}>Connect calendar</button>
      </div>
      <h3>Events</h3>
      {events.length === 0 && <p className="muted">No events in range.</p>}
      <ul className="entries">
        {events.map((event) => (
          <li key={event.item_id} className="entry">
            <div className="entry-main">
              <span>{event.title}</span>
              <span className="muted">
                {new Date(event.start_ms).toISOString()} · {event.state}
                {event.association_flag ? ` · association flagged: ${event.association_flag}` : ""}
              </span>
            </div>
            <button onClick={() => act(() => api.cancelEvent(session, event.item_id))}>
              Cancel
            </button>
          </li>
        ))}
      </ul>
      <h3>Booking links</h3>
      {links.map((link) => (
        <div key={link.item_id} className="entry">
          <div className="entry-main">
            <span>
              {link.title} ({link.kind}, {link.duration_minutes} min)
            </span>
            <span className="muted">{link.paused ? "paused" : "live"}</span>
          </div>
          <button
            onClick={() =>
              act(async () => {
                const result = await api.bookingSlots(session, link.item_id, dayStart);
                setSlots((prev) => ({ ...prev, [link.item_id]: result.slots }));
              })
            }
          >
            Show today's slots
          </button>
          <button onClick={() => act(() => api.pauseBookingLink(session, link.item_id, !link.paused))}>
            {link.paused ? "Resume" : "Pause"}
          </button>
          {(slots[link.item_id] ?? []).map(([start, end]) => (
            <div key={start} className="entry-main">
              <span className="muted">
                {new Date(start).toISOString()} – {new Date(end).toISOString()}
              </span>
              <button
                onClick={() =>
                  act(async () => {
                    const outcome = await api.bookSlot(session, link.item_id, {
                      start_ms: start,
                      guest_name: guestName,
                      guest_email: guestEmail,
                    });
                    if (outcome.booking.association_flag) {
                      setError(`booked; CRM association flagged: ${outcome.booking.association_flag}`);
                    }
                  })
                }
              >
                Book as guest
              </button>
            </div>
          ))}
        </div>
      ))}
      <div className="composer">
        <input
          placeholder="guest name"
          value={guestName}
          onChange={(e) => setGuestName(e.target.value)}
        />
        <input
          placeholder="guest email"
          value={guestEmail}
          onChange={(e) => setGuestEmail(e.target.value)}
        />
        <button
          disabled={connections.length === 0}
          onClick={() =>
            act(async () => {
              const result = await api.createBookingLink(session, {
                connection_id: connections[0].id,
                kind: "personal",
                title: "Intro call",
                duration_minutes: 60,
                window_start_minute: 540,
                window_end_minute: 1020,
                weekdays: [0, 1, 2, 3, 4, 5, 6],
              });
              setLinks((prev) => [...prev, result.link]);
            })
          }
        >
          Create booking link
        </button>
      </div>
    </div>
  );
}

const STAGES = ["Lead", "Demo", "Customer", "Churned"];

function recordText(record: CrmRecordView, keys: string[]): string {
  for (const key of keys) {
    const value = record.cells[key];
    if (typeof value === "string" && value) return value;
    if (Array.isArray(value) && value.length > 0) return value.join(", ");
  }
  return "";
}

function CrmPane({
  session,
  initialSection,
}: {
  session: Session;
  initialSection?: string;
}) {
  const [companies, setCompanies] = useState<CrmRecordView[]>([]);
  const [contacts, setContacts] = useState<CrmRecordView[]>([]);
  const [offers, setOffers] = useState<EnrichmentOfferView[]>([]);
  const [board, setBoard] = useState<{ stage: { id: string; label: string }; records: CrmRecordView[] }[]>([]);
  const [timeline, setTimeline] = useState<{ target_kind: string; source: string; at: number }[]>([]);
  const [companyName, setCompanyName] = useState("");
  const [companyDomain, setCompanyDomain] = useState("");
  const [contactName, setContactName] = useState("");
  const [contactEmail, setContactEmail] = useState("");
  const [pipelineId, setPipelineId] = useState("");
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [c, k, q] = await Promise.all([
        api.crmCompanies(session),
        api.crmContacts(session),
        api.crmEnrichmentQueue(session),
      ]);
      setCompanies(c.companies);
      setContacts(k.contacts);
      setOffers(q.offers);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  }, [session]);
  useEffect(() => {
    load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  // The pane beside the rail names a section (Stage 1.1);
  // scroll it into view when the surface opens on it.
  useEffect(() => {
    if (!initialSection) return;
    document.getElementById(`crm-${initialSection}`)?.scrollIntoView();
  }, [initialSection, companies, contacts, offers]);

  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <h3>CRM</h3>
      <div className="composer">
        <button onClick={() => act(() => api.crmSetup(session))}>Set up CRM objects</button>
        <button
          onClick={() =>
            act(async () => {
              const result = await api.crmCreatePipeline(session, "Sales", [
                "New",
                "Qualified",
                "Won",
              ]);
              setPipelineId(result.pipeline.id);
            })
          }
        >
          Create Sales pipeline
        </button>
        <button
          disabled={!pipelineId}
          onClick={() =>
            act(async () => {
              const result = await api.crmBoard(session, pipelineId);
              setBoard(result.board);
            })
          }
        >
          Show board
        </button>
      </div>
      <h4 id="crm-companies">Companies</h4>
      <ul className="entries">
        {companies.map((company) => (
          <li key={company.id} className="entry">
            <div className="entry-main">
              <span>{recordText(company, ["name"]) || recordText(company, ["domain"])}</span>
              <span className="muted">{recordText(company, ["domain"])}</span>
            </div>
            <select
              defaultValue=""
              onChange={(e) =>
                act(() =>
                  api.crmSetStage(session, company.id, e.target.value === "" ? null : e.target.value),
                )
              }
            >
              <option value="">No stage</option>
              {STAGES.map((stage) => (
                <option key={stage} value={stage}>
                  {stage}
                </option>
              ))}
            </select>
            <button
              onClick={() =>
                act(async () => {
                  const result = await api.crmTimeline(session, company.id);
                  setTimeline(result.timeline);
                })
              }
            >
              Timeline
            </button>
          </li>
        ))}
      </ul>
      <div className="composer">
        <input placeholder="company name" value={companyName} onChange={(e) => setCompanyName(e.target.value)} />
        <input placeholder="domain" value={companyDomain} onChange={(e) => setCompanyDomain(e.target.value)} />
        <button onClick={() => act(() => api.crmCreateCompany(session, companyName, companyDomain))}>
          Add company
        </button>
      </div>
      <h4 id="crm-contacts">Contacts</h4>
      <ul className="entries">
        {contacts.map((contact) => (
          <li key={contact.id} className="entry">
            <div className="entry-main">
              <span>{recordText(contact, ["name"]) || recordText(contact, ["emails"])}</span>
              <span className="muted">{recordText(contact, ["emails"])}</span>
            </div>
          </li>
        ))}
      </ul>
      <div className="composer">
        <input placeholder="contact name" value={contactName} onChange={(e) => setContactName(e.target.value)} />
        <input placeholder="email" value={contactEmail} onChange={(e) => setContactEmail(e.target.value)} />
        <button
          onClick={() =>
            act(() => api.crmCreateContact(session, contactName, contactEmail ? [contactEmail] : []))
          }
        >
          Add contact
        </button>
      </div>
      {board.length > 0 && (
        <>
          <h4>Pipeline board</h4>
          {board.map((group) => (
            <p key={group.stage.id} className="muted">
              {group.stage.label}: {group.records.length} opportunit
              {group.records.length === 1 ? "y" : "ies"}
            </p>
          ))}
        </>
      )}
      {timeline.length > 0 && (
        <>
          <h4>Timeline</h4>
          {timeline.map((entry, i) => (
            <p key={i} className="muted">
              {entry.target_kind} · {entry.source} · {new Date(entry.at).toISOString()}
            </p>
          ))}
        </>
      )}
      {offers.length > 0 && (
        <>
          <h4 id="crm-enrichment">Enrichment review queue</h4>
          {offers.map((offer) => (
            <div key={offer.id} className="entry">
              <span className="muted">
                {offer.field_name} from {offer.source}
              </span>
              <button onClick={() => act(() => api.crmApplyEnrichment(session, offer.id))}>
                Accept value
              </button>
            </div>
          ))}
        </>
      )}
    </div>
  );
}

function ImportsPane({ session }: { session: Session }) {
  const [targetId, setTargetId] = useState("");
  const [objectsJson, setObjectsJson] = useState(
    '[{ "source_id": "L1", "fields": { "name": "Ann", "email": "ann@x.com" } }]',
  );
  const [mappingJson, setMappingJson] = useState("");
  const [planId, setPlanId] = useState("");
  const [preview, setPreview] = useState<ImportPreviewEntryView[]>([]);
  const [batch, setBatch] = useState<ImportBatchView | null>(null);
  const [report, setReport] = useState("");
  const [error, setError] = useState<string | null>(null);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <h3>Imports</h3>
      <p className="muted">
        Nothing imports without a Plan and a preview: stage the Plan, read the preview, then
        execute. The Batch outcome must match the preview.
      </p>
      <div className="composer">
        <input
          placeholder="target object id (from the Databases pane)"
          value={targetId}
          onChange={(e) => setTargetId(e.target.value)}
        />
        <button
          onClick={() =>
            act(async () => {
              const view = await api.getDatabase(session, targetId);
              const nameField = view.fields.find((f) => f.name === "name") ?? view.fields[0];
              const emailField = view.fields.find((f) => f.name === "email");
              const mapping = [{ source_field: "name", target: nameField.id }];
              if (emailField) mapping.push({ source_field: "email", target: emailField.id });
              setMappingJson(JSON.stringify(mapping));
            })
          }
        >
          Map name/email fields
        </button>
      </div>
      <textarea
        rows={5}
        value={objectsJson}
        onChange={(e) => setObjectsJson(e.target.value)}
        placeholder="objects JSON"
      />
      <textarea rows={2} value={mappingJson} onChange={(e) => setMappingJson(e.target.value)} placeholder="mapping JSON" />
      <div className="composer">
        <button
          onClick={() =>
            act(async () => {
              const result = await api.stageImport(session, {
                source_kind: "json",
                target: { kind: "object", id: targetId },
                mapping: JSON.parse(mappingJson || "[]"),
                objects: JSON.parse(objectsJson),
                duplicate_policy: "skip",
              });
              setPlanId(result.plan.id);
              const previewResult = await api.importPreview(session, result.plan.id);
              setPreview(previewResult.preview);
            })
          }
        >
          Stage plan + preview
        </button>
        <button
          disabled={!planId}
          onClick={() =>
            act(async () => {
              const result = await api.executeImport(session, planId);
              setBatch(result.batch);
            })
          }
        >
          Execute import
        </button>
        <button
          disabled={!batch}
          onClick={() => act(async () => setBatch((await api.undoImport(session, batch!.item_id)).batch))}
        >
          Undo batch
        </button>
        <button
          disabled={!batch}
          onClick={() =>
            act(async () => setReport((await api.importFailureReport(session, batch!.item_id)).report))
          }
        >
          Failure report
        </button>
      </div>
      {preview.length > 0 && (
        <>
          <h4>Preview</h4>
          {preview.map((entry) => (
            <p key={entry.source_id} className="muted">
              {entry.source_id}: {entry.class} — {entry.reason}
            </p>
          ))}
        </>
      )}
      {batch && (
        <>
          <h4>
            Batch: {batch.state}
          </h4>
          {batch.notification && <p className="muted">{batch.notification}</p>}
          {batch.outcomes.map((outcome) => (
            <p key={outcome.source_id} className="muted">
              {outcome.source_id}: {outcome.outcome} — {outcome.reason}
            </p>
          ))}
        </>
      )}
      {report && <pre className="muted">{report}</pre>}
    </div>
  );
}

function formatBytes(bytes: number): string {
  if (bytes >= 1 << 30) return `${(bytes / (1 << 30)).toFixed(1)} GB`;
  if (bytes >= 1 << 20) return `${(bytes / (1 << 20)).toFixed(1)} MB`;
  return `${bytes} B`;
}

function ExportPane({ session }: { session: Session }) {
  const [plans, setPlans] = useState<PlanView[]>([]);
  const [status, setStatus] = useState<EntitlementStatusView | null>(null);
  const [exports, setExports] = useState<ExportSummaryView[]>([]);
  const [verified, setVerified] = useState<Record<string, boolean>>({});
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [p, s, e] = await Promise.all([
        api.plans(session),
        api.entitlements(session),
        api.exports(session),
      ]);
      setPlans(p.plans);
      setStatus(s.status);
      setExports(e.exports);
    } catch (err) {
      setError(err instanceof Error ? err.message : "failed");
    }
  }, [session]);
  useEffect(() => {
    load();
  }, [load]);

  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed");
    }
  };

  return (
    <div className="surface">
      {error && <p className="error">{error}</p>}
      <h3>Plans</h3>
      {plans.map((plan) => (
        <p key={plan.id} className="muted">
          {plan.name}: ${(plan.price_cents_annual / 100).toFixed(0)}/seat/mo annual
          {plan.price_cents_monthly
            ? `, $${(plan.price_cents_monthly / 100).toFixed(0)} monthly`
            : ""}{" "}
          · {formatBytes(plan.storage_bytes_per_seat)} storage/seat ·{" "}
          {plan.connected_mail_accounts === null
            ? "unlimited mail accounts"
            : `${plan.connected_mail_accounts} mail accounts`}{" "}
          · {plan.ai_credits_per_seat_month} AI credits/seat/mo
          {status?.plan.id !== plan.id && (
            <button onClick={() => act(() => api.assignPlan(session, plan.id, status?.seats ?? 1))}>
              Assign
            </button>
          )}
        </p>
      ))}
      {status && (
        <p className="muted">
          Current: {status.plan.name} · storage {formatBytes(status.storage_used_bytes)} of{" "}
          {formatBytes(status.storage_limit_bytes)} · mail accounts {status.mail_accounts_used}
          {status.mail_accounts_limit !== null ? ` of ${status.mail_accounts_limit}` : ""}
        </p>
      )}
      <h3>Workspace export</h3>
      <p className="muted">
        Administrator-only and point-in-time: the manifest states what the bundle holds, and a
        failed export is reported failed — never partial-as-complete.
      </p>
      <button onClick={() => act(() => api.createExport(session))}>Run export</button>
      {exports.map((entry) => (
        <div key={entry.item_id} className="entry">
          <div className="entry-main">
            <span>
              {entry.state} · as of {new Date(entry.as_of).toISOString()}
            </span>
            <span className="muted">
              {entry.manifest.map((m) => `${m.class}: ${m.count}`).join(" · ")}
              {entry.failure_reason ? ` · failed: ${entry.failure_reason}` : ""}
              {verified[entry.item_id] !== undefined
                ? ` · verified: ${verified[entry.item_id] ? "yes" : "NO"}`
                : ""}
            </span>
          </div>
          <button
            onClick={() =>
              act(async () => {
                const result = await api.verifyExport(session, entry.item_id);
                setVerified((prev) => ({ ...prev, [entry.item_id]: result.verified }));
              })
            }
          >
            Verify
          </button>
          <button
            onClick={() =>
              act(async () => {
                const result = await api.downloadExport(session, entry.item_id);
                const blob = new Blob([result.artefact], { type: "application/json" });
                const url = URL.createObjectURL(blob);
                const a = document.createElement("a");
                a.href = url;
                a.download = "workspace-export.json";
                a.click();
                URL.revokeObjectURL(url);
              })
            }
          >
            Download
          </button>
          <button onClick={() => act(() => api.deleteExport(session, entry.item_id))}>
            Delete
          </button>
        </div>
      ))}
    </div>
  );
}

function M3PendingPane({ title }: { session: Session; title: string }) {
  return (
    <div className="surface">
      <h2>{title}</h2>
      <p className="muted">This surface is being built in this milestone.</p>
    </div>
  );
}

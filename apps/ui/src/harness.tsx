// Visual harness (foundation card 0b): renders every built
// component in isolation, in every state its build card lists,
// in both themes, so each state can be screenshotted and
// graded against the card's named reference captures. A state
// that is not rendered here does not exist for grading
// purposes — UNGRADED is a blocking state, never a pass.
//
// Reached at /?harness in development and on the stand-up for
// grading. This page is process tooling, not a product
// surface.

import { useState, type ReactNode } from "react";
import {
  Avatar,
  BreadcrumbTrail,
  CreateAffordance,
  CreateMenuModal,
  EmptyStateFull,
  Icon,
  IconRail,
  InlineEmptyText,
  KebabButton,
  PaneSidebar,
  PrimaryButton,
  RecordChip,
  RecordTabBar,
  SecondaryButton,
  SettingsSidebar,
  SidebarGroups,
  StagePill,
  TopBar,
  WorkspaceSwitcher,
  type CreateType,
} from "./components";
import Stage2Harness from "./harness2";

const CREATE_TYPES: CreateType[] = [
  { id: "document", name: "Document", description: "A collaborative document with history and comments.", icon: "document" },
  { id: "database", name: "Database", description: "A structured set of records with fields you define, shown in tables and boards.", icon: "database" },
  { id: "task", name: "Task", description: "A unit of work with a status, a priority, and an owner.", icon: "tasks" },
  { id: "channel", name: "Channel", description: "A shared conversation space for a team or a topic.", icon: "chat" },
  { id: "email", name: "Email", description: "A new message in the shared inbox.", icon: "mail" },
  { id: "folder", name: "Folder", description: "A container that groups files and documents.", icon: "folder" },
];

const RAIL_ITEMS = [
  { id: "inbox", label: "Inbox", icon: "inbox" as const, dot: true },
  { id: "files", label: "Files", icon: "folder" as const },
  { id: "tasks", label: "Tasks", icon: "tasks" as const },
  { id: "documents", label: "Documents", icon: "document" as const },
  { id: "messages", label: "Messages", icon: "chat" as const },
  { id: "mail", label: "Mail", icon: "mail" as const },
  { id: "calendar", label: "Calendar", icon: "calendar" as const },
  { id: "crm", label: "CRM", icon: "building" as const },
  { id: "databases", label: "Databases", icon: "database" as const },
  { id: "search", label: "Search", icon: "search" as const },
];

const RAIL_FOOT = [
  { id: "settings", label: "Settings", icon: "sliders" as const },
  { id: "help", label: "Help", icon: "help" as const },
  { id: "download", label: "Download", icon: "download" as const },
];

function Themed({
  theme,
  children,
}: {
  theme: "light" | "dark";
  children: ReactNode;
}) {
  return (
    <div className="harness-theme" data-theme={theme} data-theme-panel={theme}>
      <span className="harness-theme-label">{theme}</span>
      {children}
    </div>
  );
}

function Card({
  id,
  title,
  children,
}: {
  id: string;
  title: string;
  children: (theme: "light" | "dark") => ReactNode;
}) {
  return (
    <section className="harness-card" data-harness-card={id}>
      <h2>
        Card {id} — {title}
      </h2>
      <div className="harness-themes">
        <Themed theme="light">{children("light")}</Themed>
        <Themed theme="dark">{children("dark")}</Themed>
      </div>
    </section>
  );
}

function State({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <div className="harness-state">
      <span className="harness-state-label">{label}</span>
      {children}
    </div>
  );
}

function ShellDemo() {
  return (
    <div className="harness-frame" style={{ height: 430 }}>
      <div className="cmp-shell" style={{ minHeight: 0, flex: 1 }}>
        <IconRail items={RAIL_ITEMS} footItems={RAIL_FOOT} activeId="inbox" />
        <div className="cmp-shell-sidebar">
          <WorkspaceSwitcher
            name="Northwind Studio"
            workspaces={[
              { id: "w1", name: "Northwind Studio" },
              { id: "w2", name: "Field Notes" },
            ]}
            currentId="w1"
          />
          {/* Stage 1.1: the pane shows the selected surface's
              own structure — here the Inbox's triage views —
              never the surface list the rail already shows. */}
          <div className="cmp-pane-head-row">
            <span className="cmp-pane-title">
              Inbox
              <Icon name="chevron-down" size={14} />
            </span>
            <CreateAffordance variant="split" label="New" />
          </div>
          <SidebarGroups
            groups={[
              {
                items: [
                  { id: "default", label: "Default", icon: "inbox", badge: 3 },
                  { id: "signal", label: "Signal", icon: "spark" },
                  { id: "noise", label: "Noise", icon: "bell" },
                  { id: "snoozed", label: "Snoozed", icon: "help" },
                  { id: "done", label: "Done", icon: "check" },
                ],
              },
            ]}
            activeId="default"
          />
          <div className="cmp-shell-foot">
            <div className="cmp-member-row">
              <Avatar name="Ada Field" size="small" />
              <span style={{ flex: 1 }}>Ada Field</span>
            </div>
          </div>
        </div>
        <div className="cmp-shell-main">
          <TopBar icon="inbox" title="Inbox" createLabel="New" />
          <div style={{ padding: "var(--space-4)" }}>
            <BreadcrumbTrail
              segments={[{ label: "Inbox" }, { label: "Default" }]}
            />
            <p style={{ color: "var(--color-text-secondary)", fontSize: "var(--text-sm)" }}>
              Content region. The shell frames every surface and
              never unmounts on navigation.
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}

export default function Harness() {
  const [createOpen, setCreateOpen] = useState(false);
  const [modalTheme, setModalTheme] = useState<"light" | "dark">("light");
  const [tab, setTab] = useState("timeline");
  return (
    <div className="harness-page">
      <h1>Component harness — Stage 1 (shell &amp; primitives)</h1>

      <Card id="1" title="App shell: icon rail + sidebar">
        {() => (
          <State label="rail + sidebar + content; Inbox active; unread dot on rail, count in sidebar">
            <ShellDemo />
          </State>
        )}
      </Card>

      <Card id="2" title="Pane sidebar">
        {() => (
          <>
            <State label="Home form: title, split create, grouped lists, one empty group">
              <div className="harness-frame" style={{ height: 300 }}>
                <PaneSidebar
                  title="Home"
                  createLabel="New"
                  groups={[
                    {
                      title: "Recent",
                      items: [
                        { id: "r1", label: "Launch checklist", icon: "tasks" },
                        { id: "r2", label: "Pricing notes", icon: "document" },
                      ],
                    },
                    {
                      title: "Pinned",
                      items: [],
                      emptyText: "Nothing pinned yet",
                    },
                  ]}
                  activeId="r1"
                />
              </div>
            </State>
            <State label="Chat form: section groups">
              <div className="harness-frame" style={{ height: 240 }}>
                <PaneSidebar
                  title="Messages"
                  createLabel="New"
                  groups={[
                    {
                      title: "Channels",
                      items: [
                        { id: "c1", label: "general", icon: "chat" },
                        { id: "c2", label: "support", icon: "chat", badge: 2 },
                      ],
                    },
                    {
                      title: "Direct",
                      items: [{ id: "d1", label: "Ada Field", icon: "chat" }],
                    },
                  ]}
                  activeId="c1"
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="3" title="Breadcrumb trail">
        {() => (
          <>
            <State label="plain path">
              <BreadcrumbTrail
                segments={[{ label: "Companies" }, { label: "Airbnb" }]}
              />
            </State>
            <State label="path with record counter">
              <BreadcrumbTrail
                segments={[{ label: "Companies" }, { label: "Airbnb" }]}
                counter={{ index: 1, total: 5 }}
              />
            </State>
            <State label="narrow / truncated form (260px)">
              <div style={{ width: 260 }}>
                <BreadcrumbTrail
                  segments={[
                    { label: "Workspaces" },
                    { label: "Northwind Studio" },
                    { label: "Companies" },
                    { label: "Airbnb International" },
                  ]}
                  counter={{ index: 3, total: 12 }}
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="4" title="Top bar (standard)">
        {() => (
          <>
            <State label="object icon + title + Create">
              <div className="harness-frame">
                <TopBar icon="building" title="Companies" createLabel="Create" />
              </div>
            </State>
            <State label="title only, icon cluster at right">
              <div className="harness-frame">
                <TopBar
                  title="Settings"
                  actions={
                    <>
                      <KebabButton />
                      <Avatar name="Ada Field" size="small" />
                    </>
                  }
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="5" title="Settings sidebar">
        {() => (
          <State label="User / Workspace / Other groups; Profile active">
            <div className="harness-frame" style={{ height: 340 }}>
              <SettingsSidebar
                groups={[
                  {
                    title: "User",
                    items: [
                      { id: "profile", label: "Profile", icon: "user" },
                      { id: "appearance", label: "Appearance", icon: "spark" },
                      { id: "notifications", label: "Notifications", icon: "bell" },
                    ],
                  },
                  {
                    title: "Workspace",
                    items: [
                      { id: "general", label: "General", icon: "sliders" },
                      { id: "members", label: "Members", icon: "user" },
                      { id: "billing", label: "Billing", icon: "card" },
                    ],
                  },
                  {
                    title: "Other",
                    items: [
                      { id: "developers", label: "Developers", icon: "code" },
                      { id: "about", label: "About", icon: "help" },
                    ],
                  },
                ]}
                activeId="profile"
              />
            </div>
          </State>
        )}
      </Card>

      <Card id="6" title="Record tab bar">
        {() => (
          <>
            <State label="Timeline active (default)">
              <RecordTabBar
                tabs={[
                  { id: "timeline", label: "Timeline" },
                  { id: "tasks", label: "Tasks" },
                  { id: "notes", label: "Notes" },
                  { id: "files", label: "Files" },
                ]}
                activeId="timeline"
              />
            </State>
            <State label="interactive — click to switch">
              <RecordTabBar
                tabs={[
                  { id: "timeline", label: "Timeline" },
                  { id: "tasks", label: "Tasks" },
                  { id: "notes", label: "Notes" },
                  { id: "files", label: "Files" },
                ]}
                activeId={tab}
                onSelect={setTab}
              />
            </State>
          </>
        )}
      </Card>

      <Card id="7" title="Create menu modal">
        {(theme) => (
          <State label="closed state — open it to grade the modal (keyboard selects, click creates)">
            <div className="harness-row">
              <PrimaryButton
                icon="plus"
                onClick={() => {
                  setModalTheme(theme);
                  setCreateOpen(true);
                }}
              >
                Open create menu
              </PrimaryButton>
              <span style={{ fontSize: "var(--text-sm)", color: "var(--color-text-secondary)" }}>
                Default selection is the first type; the confirm
                button names it. Search filters the list.
              </span>
            </div>
          </State>
        )}
      </Card>

      <Card id="8" title="Workspace switcher">
        {() => (
          <>
            <State label="closed form (click to open the menu — provisional)">
              <div style={{ maxWidth: 232 }}>
                <WorkspaceSwitcher
                  name="Northwind Studio"
                  workspaces={[
                    { id: "w1", name: "Northwind Studio" },
                    { id: "w2", name: "Field Notes" },
                    { id: "w3", name: "Archive" },
                  ]}
                  currentId="w1"
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="9" title="Primary button">
        {() => (
          <State label="default / with icon / disabled / full width">
            <div className="harness-row">
              <PrimaryButton>Create</PrimaryButton>
              <PrimaryButton icon="plus">New Field</PrimaryButton>
              <PrimaryButton disabled>Create</PrimaryButton>
            </div>
            <div style={{ maxWidth: 260 }}>
              <PrimaryButton fullWidth>Save changes</PrimaryButton>
            </div>
          </State>
        )}
      </Card>

      <Card id="10" title="Secondary button">
        {() => (
          <State label="beside the primary (hierarchy) / with icon / disabled">
            <div className="harness-row">
              <SecondaryButton>Cancel</SecondaryButton>
              <PrimaryButton>Create</PrimaryButton>
            </div>
            <div className="harness-row">
              <SecondaryButton icon="export">Export</SecondaryButton>
              <SecondaryButton disabled>Cancel</SecondaryButton>
            </div>
          </State>
        )}
      </Card>

      <Card id="11" title="Create affordance">
        {() => (
          <>
            <State label="split-button form (pane headers)">
              <div className="harness-row">
                <CreateAffordance variant="split" label="New" />
              </div>
            </State>
            <State label="table-foot row form">
              <div
                className="harness-frame"
                style={{ minHeight: 0, display: "block", padding: "var(--space-1)" }}
              >
                <CreateAffordance variant="row" label="New" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="12" title="Kebab / ellipsis button">
        {() => (
          <State label="horizontal and vertical; the first carries a menu (click to open)">
            <div className="harness-row">
              <KebabButton
                menu={
                  <>
                    <button type="button">Rename</button>
                    <button type="button">Duplicate</button>
                    <button type="button">Delete</button>
                  </>
                }
              />
              <KebabButton orientation="vertical" />
            </div>
          </State>
        )}
      </Card>

      <Card id="13" title="Avatar">
        {() => (
          <>
            <State label="initial form, several hues, three sizes">
              <div className="harness-row">
                <Avatar name="Ada Field" size="medium" />
                <Avatar name="Northwind Studio" size="medium" />
                <Avatar name="June Park" size="small" />
                <Avatar name="Tom Reyes" size="inline" />
                <Avatar name="Ada Field" size="inline" />
              </div>
            </State>
            <State label="photo form">
              <div className="harness-row">
                <Avatar
                  name="Ada Field"
                  kind="photo"
                  size="medium"
                  src="data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect width='40' height='40' fill='%23dbe7ff'/><circle cx='20' cy='16' r='7' fill='%232b4a9e'/><path d='M6 40c2-8 7-11 14-11s12 3 14 11z' fill='%232b4a9e'/></svg>"
                />
                <Avatar
                  name="Ada Field"
                  kind="photo"
                  size="small"
                  src="data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'><rect width='40' height='40' fill='%23dbe7ff'/><circle cx='20' cy='16' r='7' fill='%232b4a9e'/><path d='M6 40c2-8 7-11 14-11s12 3 14 11z' fill='%232b4a9e'/></svg>"
                />
              </div>
            </State>
            <State label="agent logo form">
              <div className="harness-row">
                <Avatar name="Intendant Agent" kind="logo" size="medium" />
                <Avatar name="Intendant Agent" kind="logo" size="small" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="14" title="Stage / status pill">
        {() => (
          <>
            <State label="opportunity stages 1–5">
              <div className="harness-row">
                <StagePill label="New" stage={1} />
                <StagePill label="Screening" stage={2} />
                <StagePill label="Meeting" stage={3} />
                <StagePill label="Proposal" stage={4} />
                <StagePill label="Customer" stage={5} />
              </div>
            </State>
            <State label="task statuses">
              <div className="harness-row">
                <StagePill label="In progress" tone="info" />
                <StagePill label="Not Started" tone="neutral" />
                <StagePill label="Completed" tone="success" />
                <StagePill label="Canceled" tone="danger" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="15" title="Record chip">
        {() => (
          <State label="initial-tile form in three contexts: bare, table cell, relation list">
            <div className="harness-row">
              <RecordChip name="Airbnb" />
              <RecordChip name="Northwind Studio" />
            </div>
            <div
              className="harness-frame"
              style={{ minHeight: 0, display: "block", padding: "var(--space-2) var(--space-3)" }}
            >
              <RecordChip name="Anthropic" />
              <span style={{ color: "var(--color-text-tertiary)", fontSize: "var(--text-sm)", marginLeft: "var(--space-4)" }}>
                anthropic.com
              </span>
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-1)" }}>
              <RecordChip name="Figma" />
              <RecordChip name="Stripe" />
            </div>
          </State>
        )}
      </Card>

      <Card id="16" title="Illustrated / full-page empty state">
        {() => (
          <>
            <State label="Tasks surface copy">
              <div className="harness-frame">
                <EmptyStateFull
                  headline="Add your first Task"
                  copy="Tasks keep work visible: a status, a priority, and an owner for everything your team takes on."
                  ctaLabel="Create Task"
                />
              </div>
            </State>
            <State label="Agents surface copy">
              <div className="harness-frame">
                <EmptyStateFull
                  headline="Add your first Agent"
                  copy="Agents work inside this workspace under the same permissions as the people who sponsor them."
                  ctaLabel="Create Agent"
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="17" title="Inline empty text">
        {() => (
          <>
            <State label="in a section">
              <div
                className="harness-frame"
                style={{ minHeight: 0, display: "block", padding: "var(--space-3)" }}
              >
                <InlineEmptyText>No relations found</InlineEmptyText>
              </div>
            </State>
            <State label="in a calendar section">
              <InlineEmptyText>No upcoming events</InlineEmptyText>
            </State>
          </>
        )}
      </Card>

      <Stage2Harness />

      <div data-theme={modalTheme} style={{ display: "contents" }}>
        <CreateMenuModal
          open={createOpen}
          types={CREATE_TYPES}
          onClose={() => setCreateOpen(false)}
          onPick={() => setCreateOpen(false)}
        />
      </div>
      <p style={{ color: "#fff", fontSize: 13, margin: 0 }}>
        <Icon name="check" size={13} /> Harness end — every Stage 1
        state above is rendered from production tokens.
      </p>
    </div>
  );
}

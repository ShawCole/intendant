// Visual harness, Stage 2 (the CRM core loop, cards 18–38):
// renders every Stage 2 component in the states its build
// card lists, in both themes, against demo metadata and data
// shaped like the real object registry. A state that is not
// rendered here does not exist for grading purposes.

import { useMemo, useState, type ReactNode } from "react";
import {
  AggregateFooter,
  Avatar,
  BoardCard,
  Composer,
  CreateRecordPanel,
  CrmSidebar,
  DataTable,
  EmptyStateFull,
  FieldGroupSection,
  FieldRow,
  Icon,
  KanbanBoard,
  PrimaryButton,
  RecordHeader,
  RecordIconCluster,
  RecordPageLayout,
  RecordSidePanel,
  RelationSection,
  RichTextBody,
  RichTextEditor,
  SearchField,
  SecondaryButton,
  SelectField,
  TextInput,
  ViewBar,
  applyView,
  type FieldDef,
  type RecordData,
  type ViewState,
} from "./components";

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

/* ------------------------------------------- demo metadata */

const STAGE_OPTIONS = [
  { value: "New", label: "New", stage: 1 as const },
  { value: "Screening", label: "Screening", stage: 2 as const },
  { value: "Meeting", label: "Meeting", stage: 3 as const },
  { value: "Proposal", label: "Proposal", stage: 4 as const },
  { value: "Customer", label: "Customer", stage: 5 as const },
];

const COMPANY_FIELDS: FieldDef[] = [
  { id: "name", label: "Name", type: "Text", group: "General" },
  { id: "domain", label: "Domain", type: "Links", linkKind: "domain", group: "General" },
  { id: "stage", label: "Stage", type: "Select", options: STAGE_OPTIONS, group: "Business" },
  { id: "revenue", label: "Revenue", type: "Currency", group: "Business" },
  { id: "employees", label: "Employees", type: "Number", group: "Business" },
  { id: "lastInteraction", label: "Last interaction", type: "DateTime", group: "System" },
  { id: "owner", label: "Owner", type: "Actor", group: "System" },
];

const COMPANIES: RecordData[] = [
  { id: "c1", values: { name: "Airbnb", domain: { domain: "airbnb.com" }, stage: "Customer", revenue: { micros: 9_900_000_000_000, code: "USD" }, employees: 6900, lastInteraction: Date.UTC(2026, 11, 5, 15, 30), owner: "Ada Field" } },
  { id: "c2", values: { name: "Anthropic", domain: { domain: "anthropic.com" }, stage: "Proposal", revenue: { micros: 3_000_000_000_000, code: "USD" }, employees: 2400, lastInteraction: Date.UTC(2026, 11, 6, 9, 12), owner: "Ada Field" } },
  { id: "c3", values: { name: "Stripe", domain: { domain: "stripe.com" }, stage: "Meeting", revenue: { micros: 5_100_000_000_000, code: "USD" }, employees: 8200, lastInteraction: Date.UTC(2026, 11, 2, 18, 45), owner: "June Park" } },
  { id: "c4", values: { name: "Figma", domain: { domain: "figma.com" }, stage: "Screening", revenue: null, employees: 1600, lastInteraction: Date.UTC(2026, 10, 28, 11, 0), owner: "June Park" } },
  { id: "c5", values: { name: "Notion", domain: null, stage: "New", revenue: null, employees: null, lastInteraction: null, owner: null } },
  { id: "c6", values: { name: "Linear", domain: { domain: "linear.app" }, stage: "Meeting", revenue: { micros: 720_000_000_000, code: "USD" }, employees: 320, lastInteraction: Date.UTC(2026, 11, 7, 8, 5), owner: "Tom Reyes" } },
];

const PEOPLE_FIELDS: FieldDef[] = [
  { id: "name", label: "Name", type: "Text", group: "General" },
  { id: "emails", label: "Email", type: "Emails", group: "Contact" },
  { id: "phones", label: "Phone", type: "Phones", group: "Contact" },
  { id: "company", label: "Company", type: "Relation", group: "Work" },
  { id: "role", label: "Role", type: "Text", group: "Work" },
];

const PEOPLE: RecordData[] = [
  { id: "p1", values: { name: "Maya Chen", emails: ["maya@airbnb.com"], phones: ["+1 415 555 0132"], company: [{ id: "c1", name: "Airbnb" }], role: "Head of Partnerships" } },
  { id: "p2", values: { name: "Jordan Ellis", emails: ["jordan@anthropic.com"], phones: [], company: [{ id: "c2", name: "Anthropic" }], role: "Ops Lead" } },
  { id: "p3", values: { name: "Priya Nair", emails: [], phones: [], company: [{ id: "c1", name: "Airbnb" }], role: "" } },
];

const DEAL_STAGE_FIELD: FieldDef = {
  id: "stage",
  label: "Stage",
  type: "Select",
  options: STAGE_OPTIONS,
};

const DEAL_FIELDS: FieldDef[] = [
  { id: "name", label: "Opportunity", type: "Text" },
  DEAL_STAGE_FIELD,
  { id: "amount", label: "Amount", type: "Currency" },
  { id: "closeDate", label: "Close date", type: "Date" },
  { id: "company", label: "Company", type: "Relation" },
];

const DEALS: RecordData[] = [
  { id: "d1", values: { name: "Airbnb — Platform expansion", stage: "Proposal", amount: { micros: 240_000_000_000, code: "USD" }, closeDate: "2027-01-30", company: [{ id: "c1", name: "Airbnb" }] } },
  { id: "d2", values: { name: "Anthropic — Pilot", stage: "Meeting", amount: { micros: 85_000_000_000, code: "USD" }, closeDate: "2027-02-14", company: [{ id: "c2", name: "Anthropic" }] } },
  { id: "d3", values: { name: "Stripe — Renewal", stage: "Customer", amount: { micros: 410_000_000_000, code: "USD" }, closeDate: "2026-12-20", company: [{ id: "c3", name: "Stripe" }] } },
  { id: "d4", values: { name: "Figma — Team plan", stage: "Screening", amount: { micros: 36_000_000_000, code: "USD" }, closeDate: "2027-03-05", company: [{ id: "c4", name: "Figma" }] } },
  { id: "d5", values: { name: "Linear — Evaluation", stage: "New", amount: { micros: 12_000_000_000, code: "USD" }, closeDate: "2027-03-22", company: [{ id: "c6", name: "Linear" }] } },
];

const TASK_STATUS_FIELD: FieldDef = {
  id: "status",
  label: "Status",
  type: "Select",
  options: [
    { value: "Not Started", label: "Not Started", stage: 2 as const },
    { value: "In Progress", label: "In Progress", stage: 3 as const },
    { value: "In Review", label: "In Review", stage: 4 as const },
    { value: "Completed", label: "Completed", stage: 5 as const },
    { value: "Canceled", label: "Canceled", stage: 1 as const },
  ],
};

const TASK_FIELDS: FieldDef[] = [
  { id: "title", label: "Task", type: "Text" },
  TASK_STATUS_FIELD,
  { id: "priority", label: "Priority", type: "Select", options: [
    { value: "Low", label: "Low", stage: 2 as const },
    { value: "Medium", label: "Medium", stage: 3 as const },
    { value: "High", label: "High", stage: 1 as const },
  ] },
  { id: "assignee", label: "Assignee", type: "Actor" },
];

const TASKS: RecordData[] = [
  { id: "t1", values: { title: "Draft launch announcement", status: "In Progress", priority: "High", assignee: "Ada Field" } },
  { id: "t2", values: { title: "Review pricing page", status: "Not Started", priority: "Medium", assignee: "June Park" } },
  { id: "t3", values: { title: "Ship onboarding flow", status: "In Review", priority: "High", assignee: "Tom Reyes" } },
  { id: "t4", values: { title: "Archive Q3 reports", status: "Completed", priority: "Low", assignee: "Ada Field" } },
];

const PIPELINE_FIELDS: FieldDef[] = [
  { id: "company", label: "Company", type: "Relation" },
  { id: "stage", label: "Stage", type: "Select", options: STAGE_OPTIONS },
  { id: "outcome", label: "Outcome", type: "Select", options: [
    { value: "Open", label: "Open", stage: 3 as const },
    { value: "Won", label: "Won", stage: 5 as const },
    { value: "Lost", label: "Lost", stage: 1 as const },
  ] },
  { id: "owner", label: "Owner", type: "Actor" },
  { id: "revenue", label: "Revenue", type: "Currency" },
  { id: "currency", label: "Revenue currency", type: "Text" },
];

const PIPELINE_ROWS: RecordData[] = [
  { id: "d1", values: { company: [{ id: "c1", name: "Airbnb" }], stage: "Proposal", outcome: "Open", owner: "Ada Field", revenue: { micros: 240_000_000_000, code: "USD" }, currency: "USD" } },
  { id: "d3", values: { company: [{ id: "c3", name: "Stripe" }], stage: "Customer", outcome: "Won", owner: "June Park", revenue: { micros: 410_000_000_000, code: "USD" }, currency: "USD" } },
];

const EMPTY_VIEW: ViewState = { filters: [], sort: null, hiddenFieldIds: [] };

/* ---------------------------------------------- sections */

function TableDemo({ interactive }: { interactive?: boolean }) {
  const [view, setView] = useState<ViewState>(EMPTY_VIEW);
  const [selected, setSelected] = useState<Set<string>>(new Set(["c2"]));
  const visible = useMemo(
    () => applyView(COMPANIES, COMPANY_FIELDS, view),
    [view],
  );
  const shownFields = COMPANY_FIELDS.filter(
    (f) => !view.hiddenFieldIds.includes(f.id),
  );
  return (
    <div className="harness-frame" style={{ display: "block" }}>
      <ViewBar
        viewName="All Companies"
        count={visible.length}
        fields={COMPANY_FIELDS}
        view={view}
        onViewChange={setView}
      />
      <DataTable
        fields={shownFields}
        records={visible}
        titleFieldId="name"
        sort={view.sort}
        onSortChange={(s) => setView((v) => ({ ...v, sort: s }))}
        selectedIds={interactive ? selected : undefined}
        onSelectionChange={interactive ? setSelected : undefined}
        onAddColumn={() => undefined}
        onAddRow={() => undefined}
      />
      <AggregateFooter fields={shownFields} records={visible} />
    </div>
  );
}

function RecordPageDemo() {
  const [tab, setTab] = useState("timeline");
  const [fav, setFav] = useState(false);
  const airbnb = COMPANIES[0]!;
  const groups = ["General", "Business", "System"];
  return (
    <div className="harness-frame" style={{ display: "block" }}>
      <RecordPageLayout
        header={
          <RecordHeader
            name="Airbnb"
            meta="Last interacted Dec 5, 2026, 3:30 PM"
            quickActions={[
              { label: "airbnb.com", icon: "globe" },
              { label: "Email", icon: "mail" },
              { label: "Task", icon: "tasks" },
              { label: "+ Add to pipeline", icon: "plus" },
            ]}
          />
        }
        actions={
          <RecordIconCluster
            favourite={fav}
            onToggleFavourite={() => setFav((v) => !v)}
            commentCount={2}
            hasPrev={false}
            hasNext
          />
        }
        tabs={[
          { id: "timeline", label: "Timeline" },
          { id: "tasks", label: "Tasks" },
          { id: "notes", label: "Notes" },
          { id: "files", label: "Files" },
        ]}
        activeTab={tab}
        onTabSelect={setTab}
        left={
          <>
            {groups.map((g) => (
              <FieldGroupSection key={g} title={g}>
                {COMPANY_FIELDS.filter((f) => f.group === g).map((f) => (
                  <FieldRow key={f.id} field={f} value={airbnb.values[f.id]} />
                ))}
              </FieldGroupSection>
            ))}
            <RelationSection
              title="People"
              records={[
                { id: "p1", name: "Maya Chen" },
                { id: "p3", name: "Priya Nair" },
              ]}
            />
            <RelationSection
              title="Opportunities"
              records={[{ id: "d1", name: "Airbnb — Platform expansion" }]}
            />
          </>
        }
        tabContent={
          tab === "timeline" ? (
            <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-3)" }}>
              <p style={{ margin: 0, fontSize: "var(--text-sm)", color: "var(--color-text-secondary)" }}>
                Dec 5 — Stage changed to Customer · Ada Field
              </p>
              <p style={{ margin: 0, fontSize: "var(--text-sm)", color: "var(--color-text-secondary)" }}>
                Dec 2 — Email thread with Maya Chen · Mail sync
              </p>
            </div>
          ) : (
            <p style={{ margin: 0, fontSize: "var(--text-sm)", color: "var(--color-text-tertiary)" }}>
              Nothing here yet
            </p>
          )
        }
      />
    </div>
  );
}

export default function Stage2Harness() {
  const [panelTheme, setPanelTheme] = useState<"light" | "dark">("light");
  const [sideOpen, setSideOpen] = useState(false);
  const [createOpen, setCreateOpen] = useState(false);
  const [richText, setRichText] = useState(
    "# Launch notes\nWelcome to the **beta**, @Ada Field.\n- First item\n- Second item with a [link](https://example.com)",
  );
  const [inputVal, setInputVal] = useState("Airbnb");
  const [searchVal, setSearchVal] = useState("");
  const [selVal, setSelVal] = useState<string | null>("Meeting");
  const [editableStage, setEditableStage] = useState<unknown>("Meeting");
  const [deals, setDeals] = useState<RecordData[]>(DEALS);
  const [sentLog, setSentLog] = useState<string[]>([]);

  return (
    <>
      <h1 style={{ marginTop: "var(--space-8)" }}>
        Component harness — Stage 2 (CRM core loop)
      </h1>

      <Card id="18" title="Data table">
        {() => (
          <>
            <State label="populated, 6 companies, mixed field types; one row selected (checked state token-defined, unevidenced)">
              <TableDemo interactive />
            </State>
            <State label="empty (0 records)">
              <div className="harness-frame" style={{ display: "block" }}>
                <DataTable fields={COMPANY_FIELDS} records={[]} titleFieldId="name" onAddColumn={() => undefined} />
                <AggregateFooter fields={COMPANY_FIELDS} records={[]} />
              </div>
            </State>
            <State label="loading skeleton">
              <div className="harness-frame" style={{ display: "block" }}>
                <DataTable fields={COMPANY_FIELDS} records={[]} titleFieldId="name" loading />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="19" title="Aggregate footer bar">
        {() => (
          <State label="count + LinkedIn-style empty % + revenue sum over visible rows; Add calculation on the rest">
            <div className="harness-frame" style={{ display: "block" }}>
              <DataTable fields={COMPANY_FIELDS} records={COMPANIES} titleFieldId="name" />
              <AggregateFooter fields={COMPANY_FIELDS} records={COMPANIES} />
            </div>
          </State>
        )}
      </Card>

      <Card id="20" title="View bar">
        {() => (
          <>
            <State label="over a table — Filter/Sort/Options menus open on click (menus provisional, spec-built)">
              <TableDemo />
            </State>
            <State label="over a board">
              <div className="harness-frame" style={{ display: "block" }}>
                <ViewBar viewName="Pipeline" count={deals.length} fields={DEAL_FIELDS} view={EMPTY_VIEW} onViewChange={() => undefined} />
                <KanbanBoard
                  groupField={DEAL_STAGE_FIELD}
                  records={deals}
                  cardFields={DEAL_FIELDS}
                  titleFieldId="name"
                  onMove={(rec, to) =>
                    setDeals((prev) =>
                      prev.map((r) => (r.id === rec.id ? { ...r, values: { ...r.values, stage: to } } : r)),
                    )
                  }
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="21" title="Kanban board">
        {() => (
          <>
            <State label="pipeline stages, populated; Customer column holds one card; drag a card to change its stage (build decision, gap #24)">
              <div className="harness-frame" style={{ display: "block" }}>
                <KanbanBoard
                  groupField={DEAL_STAGE_FIELD}
                  records={deals}
                  cardFields={DEAL_FIELDS}
                  titleFieldId="name"
                  onMove={(rec, to) =>
                    setDeals((prev) =>
                      prev.map((r) => (r.id === rec.id ? { ...r, values: { ...r.values, stage: to } } : r)),
                    )
                  }
                  onAddInColumn={() => undefined}
                />
              </div>
            </State>
            <State label="task statuses">
              <div className="harness-frame" style={{ display: "block" }}>
                <KanbanBoard
                  groupField={TASK_STATUS_FIELD}
                  records={TASKS}
                  cardFields={TASK_FIELDS}
                  titleFieldId="title"
                  onMove={() => undefined}
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="22" title="Board card">
        {() => (
          <>
            <State label="deal card (configured fields: amount, close date, company chip)">
              <div style={{ width: 248 }}>
                <BoardCard record={DEALS[0]!} fields={DEAL_FIELDS} titleFieldId="name" />
              </div>
            </State>
            <State label="task card (title, priority pill, assignee)">
              <div style={{ width: 248 }}>
                <BoardCard record={TASKS[0]!} fields={TASK_FIELDS} titleFieldId="title" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="23" title="Record page layout">
        {() => (
          <State label="company record: header + groups + relations left, tabs right, icon cluster top-right">
            <RecordPageDemo />
          </State>
        )}
      </Card>

      <Card id="24" title="Record header">
        {() => (
          <>
            <State label="tile + name + last-interacted meta + quick-action chips">
              <RecordHeader
                name="Airbnb"
                meta="Last interacted Dec 5, 2026, 3:30 PM"
                quickActions={[
                  { label: "airbnb.com", icon: "globe" },
                  { label: "Email", icon: "mail" },
                  { label: "Task", icon: "tasks" },
                  { label: "+ Add to pipeline", icon: "plus" },
                ]}
              />
            </State>
            <State label="with settled attribution (agent last touch, per the design brief)">
              <RecordHeader
                name="Anthropic"
                meta="Last interacted Dec 6, 2026, 9:12 AM"
                attribution={{ actorName: "Enrichment Agent", actorKind: "agent", detail: "session: Q4 enrichment" }}
              />
            </State>
          </>
        )}
      </Card>

      <Card id="25" title="Field group section">
        {() => (
          <State label="metadata-defined groups; chevron collapses (collapsed form provisional)">
            <div style={{ maxWidth: 420 }}>
              <FieldGroupSection title="General">
                <FieldRow field={COMPANY_FIELDS[0]!} value="Airbnb" />
                <FieldRow field={COMPANY_FIELDS[1]!} value={{ domain: "airbnb.com" }} />
              </FieldGroupSection>
              <FieldGroupSection title="Business">
                <FieldRow field={COMPANY_FIELDS[2]!} value="Customer" />
                <FieldRow field={COMPANY_FIELDS[3]!} value={{ micros: 9_900_000_000_000, code: "USD" }} />
              </FieldGroupSection>
            </div>
          </State>
        )}
      </Card>

      <Card id="26" title="Field row">
        {() => (
          <>
            <State label="evidenced types, filled and empty (placeholder)">
              <div style={{ maxWidth: 420 }}>
                <FieldRow field={COMPANY_FIELDS[0]!} value="Airbnb" />
                <FieldRow field={COMPANY_FIELDS[2]!} value="Meeting" />
                <FieldRow field={COMPANY_FIELDS[1]!} value={{ domain: "airbnb.com" }} />
                <FieldRow field={COMPANY_FIELDS[3]!} value={{ micros: 5_100_000_000_000, code: "USD" }} />
                <FieldRow field={COMPANY_FIELDS[5]!} value={Date.UTC(2026, 11, 2, 18, 45)} />
                <FieldRow field={COMPANY_FIELDS[6]!} value="June Park" />
                <FieldRow field={COMPANY_FIELDS[3]!} value={null} />
              </div>
            </State>
            <State label="spec-only types (provisional — graded against the value domains): Rating, Full Name, Morph Relation, Structured JSON, Array">
              <div style={{ maxWidth: 420 }}>
                <FieldRow field={{ id: "rating", label: "Rating", type: "Rating" }} value={4} />
                <FieldRow field={{ id: "fn", label: "Full name", type: "FullName" }} value={{ first: "Maya", last: "Chen" }} />
                <FieldRow field={{ id: "mr", label: "Attachments", type: "MorphRelation" }} value={[{ id: "x1", name: "Q4 brief.pdf" }]} />
                <FieldRow field={{ id: "json", label: "Metadata", type: "Json" }} value={{ source: "import", tier: 2 }} />
                <FieldRow field={{ id: "arr", label: "Tags", type: "Array" }} value={["enterprise", "west"]} />
              </div>
            </State>
            <State label="edit-in-place (provisional): click the stage value">
              <div style={{ maxWidth: 420 }}>
                <FieldRow
                  field={COMPANY_FIELDS[2]!}
                  value={editableStage}
                  editable
                  onCommit={setEditableStage}
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="27" title="Relation section">
        {() => (
          <>
            <State label="populated — chips are the linked records, viewed from this end">
              <div style={{ maxWidth: 380 }}>
                <RelationSection
                  title="People"
                  records={[
                    { id: "p1", name: "Maya Chen" },
                    { id: "p3", name: "Priya Nair" },
                  ]}
                />
              </div>
            </State>
            <State label="empty — heading + add affordance, not a blank block">
              <div style={{ maxWidth: 380 }}>
                <RelationSection title="Opportunities" records={[]} onAdd={() => undefined} />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="28" title="Record side panel">
        {(theme) => (
          <State label="opens over the list (dark form provisional, unevidenced)">
            <PrimaryButton
              onClick={() => {
                setPanelTheme(theme);
                setSideOpen(true);
              }}
            >
              Open record panel
            </PrimaryButton>
          </State>
        )}
      </Card>

      <Card id="29" title="Record icon action cluster">
        {() => (
          <>
            <State label="settled; prev disabled at the list start">
              <RecordIconCluster commentCount={2} hasPrev={false} hasNext />
            </State>
            <State label="favourite on (filled state unevidenced, token-defined)">
              <RecordIconCluster favourite hasPrev hasNext />
            </State>
          </>
        )}
      </Card>

      <Card id="30" title="Text input">
        {() => (
          <>
            <State label="filled / empty / error">
              <div style={{ maxWidth: 320, display: "flex", flexDirection: "column", gap: "var(--space-3)" }}>
                <TextInput label="Name" value={inputVal} onChange={setInputVal} />
                <TextInput label="Domain" value="" onChange={() => undefined} placeholder="example.com" />
                <TextInput label="Domain" value="not a domain" onChange={() => undefined} error="Enter a valid domain" />
              </div>
            </State>
            <State label="focused state renders when the first field is focused (blue outline)">
              <div style={{ maxWidth: 320 }}>
                <TextInput label="Name" value="" onChange={() => undefined} placeholder="Focus me" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="31" title="Search field">
        {() => (
          <>
            <State label="pane placement">
              <div style={{ maxWidth: 260 }}>
                <SearchField value={searchVal} onChange={setSearchVal} placeholder="Search companies…" />
              </div>
            </State>
            <State label="settings placement, query entered">
              <div style={{ maxWidth: 320 }}>
                <SearchField value="field" onChange={() => undefined} placeholder="Search a field…" placement="settings" />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="32" title="Composer (unified input)">
        {() => (
          <>
            <State label="channel variant — type @ for mentions, / for skills; send enables with text">
              <Composer
                variant="channel"
                people={[
                  { id: "u1", name: "Ada Field" },
                  { id: "u2", name: "June Park" },
                ]}
                commands={[
                  { id: "s1", label: "summarise" },
                  { id: "s2", label: "draft-reply" },
                ]}
                onSend={(t) => setSentLog((l) => [...l, t])}
              />
              {sentLog.length > 0 && (
                <p style={{ fontSize: "var(--text-sm)", color: "var(--color-text-secondary)" }}>
                  Sent: {sentLog[sentLog.length - 1]}
                </p>
              )}
            </State>
            <State label="comment variant">
              <Composer variant="comment" onSend={() => undefined} />
            </State>
            <State label="discussion variant">
              <Composer variant="discussion" onSend={() => undefined} />
            </State>
            <State label="agent variant (model picker slot — card 57 lands in Stage 6)">
              <Composer
                variant="agent"
                placeholder="Ask the agent… @ mention, / skills"
                agentExtras={
                  <span className="cmp-quick-chip" style={{ alignSelf: "center" }}>
                    <Icon name="spark" size={13} />
                    Default model
                  </span>
                }
                onSend={() => undefined}
              />
            </State>
          </>
        )}
      </Card>

      <Card id="33" title="Select / dropdown field">
        {() => (
          <>
            <State label="panel variant (click to open — lists the field's defined options only)">
              <div style={{ maxWidth: 300 }}>
                <SelectField
                  label="Stage"
                  value={selVal}
                  options={STAGE_OPTIONS}
                  onChange={setSelVal}
                  variant="panel"
                />
              </div>
            </State>
            <State label="pill variant">
              <SelectField
                value={selVal}
                options={STAGE_OPTIONS}
                onChange={setSelVal}
                variant="pill"
              />
            </State>
            <State label="settings-row variant">
              <div style={{ maxWidth: 420 }}>
                <SelectField
                  label="Record opening"
                  value="panel"
                  options={[
                    { value: "panel", label: "Side panel" },
                    { value: "page", label: "Full page" },
                  ]}
                  onChange={() => undefined}
                  variant="settings"
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="34" title="Rich text editor + body">
        {() => (
          <>
            <State label="empty editor (placeholder idiom)">
              <RichTextEditor value="" onChange={() => undefined} />
            </State>
            <State label="populated editor (provisional — unevidenced state; blocks reorder by drag)">
              <RichTextEditor value={richText} onChange={setRichText} />
            </State>
            <State label="rendered body: headings, bullets, bold, mention, link">
              <RichTextBody text={richText} />
            </State>
          </>
        )}
      </Card>

      <Card id="35" title="Create record side panel">
        {(theme) => (
          <State label="company form generated from field definitions (dark provisional)">
            <div className="harness-row">
              <PrimaryButton
                icon="plus"
                onClick={() => {
                  setPanelTheme(theme);
                  setCreateOpen(true);
                }}
              >
                New Company
              </PrimaryButton>
              <SecondaryButton
                onClick={() => {
                  setPanelTheme(theme);
                  setCreateOpen(true);
                }}
              >
                New Task (same generator)
              </SecondaryButton>
            </div>
          </State>
        )}
      </Card>

      <Card id="36" title="CRM sidebar">
        {() => (
          <State label="Records / Sales / Pipelines / footer actions">
            <div className="harness-frame" style={{ height: 430 }}>
              <CrmSidebar
                companyCount={COMPANIES.length}
                peopleCount={PEOPLE.length}
                pipelines={[{ id: "pl1", name: "Sales pipeline" }]}
                activeId="companies"
              />
            </div>
          </State>
        )}
      </Card>

      <Card id="37" title="Companies table (populated)">
        {() => (
          <>
            <State label="populated with the tutorial banner pinned on top">
              <div className="harness-frame" style={{ display: "block" }}>
                <DataTable
                  fields={COMPANY_FIELDS}
                  records={COMPANIES}
                  titleFieldId="name"
                  banner={
                    <div className="cmp-table-banner">
                      <span>Watch the tutorial: importing and organising companies</span>
                      <SecondaryButton>Watch tutorial</SecondaryButton>
                    </div>
                  }
                />
                <AggregateFooter fields={COMPANY_FIELDS} records={COMPANIES} />
              </div>
            </State>
            <State label="team-gated state (CRM unavailable until a team exists)">
              <div className="harness-frame">
                <EmptyStateFull
                  headline="Create a team to use the CRM"
                  copy="Companies, people and pipelines live in a team. Create one to start tracking your relationships."
                  ctaLabel="Create team"
                />
              </div>
            </State>
          </>
        )}
      </Card>

      <Card id="38" title="Pipeline table">
        {() => (
          <State label="deal table: company / stage / outcome / owner / revenue, with per-column calculations">
            <div className="harness-frame" style={{ display: "block" }}>
              <DataTable
                fields={PIPELINE_FIELDS}
                records={PIPELINE_ROWS}
                titleFieldId="company"
                rowNumbers
                onAddColumn={() => undefined}
              />
              <AggregateFooter fields={PIPELINE_FIELDS} records={PIPELINE_ROWS} />
            </div>
          </State>
        )}
      </Card>

      <div data-theme={panelTheme} style={{ display: "contents" }}>
        <RecordSidePanel open={sideOpen} title="Airbnb" onClose={() => setSideOpen(false)}>
          <RecordHeader name="Airbnb" meta="Last interacted Dec 5, 2026, 3:30 PM" />
          <FieldGroupSection title="General">
            <FieldRow field={COMPANY_FIELDS[0]!} value="Airbnb" />
            <FieldRow field={COMPANY_FIELDS[1]!} value={{ domain: "airbnb.com" }} />
          </FieldGroupSection>
          <FieldGroupSection title="Business">
            <FieldRow field={COMPANY_FIELDS[2]!} value="Customer" />
            <FieldRow field={COMPANY_FIELDS[3]!} value={{ micros: 9_900_000_000_000, code: "USD" }} />
          </FieldGroupSection>
          <RelationSection
            title="People"
            records={[
              { id: "p1", name: "Maya Chen" },
              { id: "p3", name: "Priya Nair" },
            ]}
          />
        </RecordSidePanel>
        <CreateRecordPanel
          open={createOpen}
          objectName="Company"
          icon="building"
          fields={COMPANY_FIELDS.slice(0, 5)}
          onClose={() => setCreateOpen(false)}
          onSubmit={() => setCreateOpen(false)}
        />
      </div>
      <p style={{ color: "#fff", fontSize: 13, margin: 0 }}>
        <Icon name="check" size={13} /> Stage 2 harness end — every
        Stage 2 state above is rendered from production tokens.
        <span style={{ marginLeft: "var(--space-3)" }}>
          <Avatar name="Ada Field" size="inline" /> demo data only
        </span>
      </p>
    </>
  );
}

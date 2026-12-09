// Shell and primitive components (Stage 1 of the component
// library). Every visual value comes from the token layer
// (tokens.css); components never hard-code colour, size,
// spacing, radius, or shadow values. Behaviour notes per
// component record the governing contract where one exists;
// where no contract governs, the behaviour is the conventional
// one and is recorded as such in the ledger.

import {
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";

/* ------------------------------------------------ icons */

export type IconName =
  | "search"
  | "home"
  | "inbox"
  | "folder"
  | "tasks"
  | "document"
  | "chat"
  | "mail"
  | "calendar"
  | "building"
  | "import"
  | "export"
  | "database"
  | "sliders"
  | "help"
  | "terminal"
  | "download"
  | "plus"
  | "chevron-down"
  | "chevron-right"
  | "dots"
  | "dots-vertical"
  | "x"
  | "check"
  | "spark"
  | "user"
  | "bell"
  | "card"
  | "code";

const ICON_PATHS: Record<IconName, ReactNode> = {
  search: (
    <>
      <circle cx="11" cy="11" r="7" />
      <path d="M20 20l-3.8-3.8" />
    </>
  ),
  home: <path d="M4 11l8-7 8 7v9a1 1 0 0 1-1 1h-5v-6h-4v6H5a1 1 0 0 1-1-1z" />,
  inbox: (
    <>
      <path d="M3 13l2.5-8h13L21 13v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" />
      <path d="M3 13h5l1.5 3h5L16 13h5" />
    </>
  ),
  folder: (
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  ),
  tasks: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="3" />
      <path d="M8.5 12.5l2.5 2.5 4.5-5.5" />
    </>
  ),
  document: (
    <>
      <path d="M6 3h8l4 4v14a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" />
      <path d="M14 3v4h4" />
    </>
  ),
  chat: (
    <path d="M4 5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H9l-5 4z" />
  ),
  mail: (
    <>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M3 7l9 6 9-6" />
    </>
  ),
  calendar: (
    <>
      <rect x="3" y="5" width="18" height="16" rx="2" />
      <path d="M3 10h18M8 3v4M16 3v4" />
    </>
  ),
  building: (
    <>
      <path d="M4 21V5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v16" />
      <path d="M15 9h4a1 1 0 0 1 1 1v11" />
      <path d="M2 21h20" />
      <path d="M7.5 8h3M7.5 12h3M7.5 16h3" />
    </>
  ),
  import: (
    <>
      <path d="M12 3v10M8 9.5L12 13l4-3.5" />
      <path d="M3 17v2a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-2" />
    </>
  ),
  export: (
    <>
      <path d="M12 13V3M8 6.5L12 3l4 3.5" />
      <path d="M3 17v2a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-2" />
    </>
  ),
  database: (
    <>
      <ellipse cx="12" cy="5.5" rx="8" ry="2.8" />
      <path d="M4 5.5v13c0 1.6 3.6 2.9 8 2.9s8-1.3 8-2.9v-13" />
      <path d="M4 12c0 1.6 3.6 2.9 8 2.9s8-1.3 8-2.9" />
    </>
  ),
  sliders: (
    <>
      <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
      <circle cx="15" cy="7" r="2.2" />
      <circle cx="9" cy="17" r="2.2" />
    </>
  ),
  help: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M9.4 9.2A2.7 2.7 0 1 1 12 12.4c-.8.3-1.2.9-1.2 1.9" />
      <path d="M12 17.2h.01" />
    </>
  ),
  terminal: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M7 9l3 3-3 3M12.5 15.5H17" />
    </>
  ),
  download: (
    <>
      <path d="M12 3v11M7.5 10.5L12 14l4.5-3.5" />
      <path d="M4 19h16" />
    </>
  ),
  plus: <path d="M12 4v16M4 12h16" />,
  "chevron-down": <path d="M5 9.5l7 7 7-7" />,
  "chevron-right": <path d="M9.5 5l7 7-7 7" />,
  dots: (
    <>
      <circle cx="5" cy="12" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="19" cy="12" r="1.4" fill="currentColor" stroke="none" />
    </>
  ),
  "dots-vertical": (
    <>
      <circle cx="12" cy="5" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.4" fill="currentColor" stroke="none" />
      <circle cx="12" cy="19" r="1.4" fill="currentColor" stroke="none" />
    </>
  ),
  x: <path d="M5 5l14 14M19 5L5 19" />,
  check: <path d="M4.5 12.5l5 5 10-11" />,
  spark: (
    <path d="M12 3l1.8 5.7L19.5 10l-5.7 1.8L12 17.5l-1.8-5.7L4.5 10l5.7-1.7z" />
  ),
  user: (
    <>
      <circle cx="12" cy="8" r="3.6" />
      <path d="M5 20c1.4-3.6 4-5.2 7-5.2s5.6 1.6 7 5.2" />
    </>
  ),
  bell: (
    <>
      <path d="M6 16v-4.5a6 6 0 0 1 12 0V16l1.6 3.2H4.4z" />
      <path d="M10 21a2.2 2.2 0 0 0 4 0" />
    </>
  ),
  card: (
    <>
      <rect x="3" y="5.5" width="18" height="13" rx="2" />
      <path d="M3 10h18" />
    </>
  ),
  code: <path d="M8.5 7L3.5 12l5 5M15.5 7l5 5-5 5" />,
};

export function Icon({
  name,
  size = 20,
}: {
  name: IconName;
  size?: number;
}) {
  return (
    <svg
      className="cmp-icon"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {ICON_PATHS[name]}
    </svg>
  );
}

/* --------------------------------------- shared helpers */

function hueIndex(seed: string): number {
  let h = 0;
  for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) >>> 0;
  return h % 6;
}

function initialsOf(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "?";
  if (parts.length === 1) return parts[0].slice(0, 1).toUpperCase();
  return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
}

/* --------------------------------------------- avatar */

export function Avatar({
  name,
  src,
  kind = "initial",
  size = "medium",
}: {
  name: string;
  src?: string;
  kind?: "photo" | "initial" | "logo";
  size?: "inline" | "small" | "medium";
}) {
  const cls = `cmp-avatar cmp-avatar-${size} cmp-hue-${hueIndex(name)}`;
  if (kind === "photo" && src) {
    return <img className={`${cls} cmp-avatar-photo`} src={src} alt={name} />;
  }
  if (kind === "logo") {
    return (
      <span className={`${cls} cmp-avatar-logo`} role="img" aria-label={name}>
        <Icon name="spark" size={size === "inline" ? 11 : 14} />
      </span>
    );
  }
  return (
    <span className={cls} role="img" aria-label={name}>
      {initialsOf(name)}
    </span>
  );
}

/* -------------------------------------------- buttons */

export function PrimaryButton({
  children,
  icon,
  disabled,
  fullWidth,
  onClick,
  type,
}: {
  children: ReactNode;
  icon?: IconName;
  disabled?: boolean;
  fullWidth?: boolean;
  onClick?: () => void;
  type?: "button" | "submit";
}) {
  return (
    <button
      type={type ?? "button"}
      className={`cmp-btn-primary${fullWidth ? " cmp-btn-full" : ""}`}
      disabled={disabled}
      onClick={onClick}
    >
      {icon && <Icon name={icon} size={15} />}
      {children}
    </button>
  );
}

export function SecondaryButton({
  children,
  icon,
  disabled,
  fullWidth,
  onClick,
}: {
  children: ReactNode;
  icon?: IconName;
  disabled?: boolean;
  fullWidth?: boolean;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      className={`cmp-btn-secondary${fullWidth ? " cmp-btn-full" : ""}`}
      disabled={disabled}
      onClick={onClick}
    >
      {icon && <Icon name={icon} size={15} />}
      {children}
    </button>
  );
}

export function KebabButton({
  orientation = "horizontal",
  label = "More actions",
  menu,
}: {
  orientation?: "horizontal" | "vertical";
  label?: string;
  menu?: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open ]);
  return (
    <span className="cmp-kebab-wrap" ref={ref}>
      <button
        type="button"
        className="cmp-kebab"
        aria-label={label}
        aria-haspopup={menu ? "menu" : undefined}
        aria-expanded={menu ? open : undefined}
        onClick={() => setOpen((v) => !v)}
      >
        <Icon name={orientation === "horizontal" ? "dots" : "dots-vertical"} size={16} />
      </button>
      {open && menu && (
        <div className="cmp-kebab-menu" role="menu" onClick={() => setOpen(false)}>
          {menu}
        </div>
      )}
    </span>
  );
}

export function CreateAffordance({
  variant,
  label = "New",
  onCreate,
  onChevron,
}: {
  variant: "split" | "row";
  label?: string;
  onCreate?: () => void;
  onChevron?: () => void;
}) {
  if (variant === "row") {
    return (
      <button type="button" className="cmp-add-row" onClick={onCreate}>
        <Icon name="plus" size={14} />
        Add {label}
      </button>
    );
  }
  return (
    <span className="cmp-split">
      <button type="button" className="cmp-split-main" onClick={onCreate}>
        <Icon name="plus" size={14} />
        {label}
      </button>
      <button
        type="button"
        className="cmp-split-chevron"
        aria-label={`More ${label} options`}
        onClick={onChevron}
      >
        <Icon name="chevron-down" size={14} />
      </button>
    </span>
  );
}

/* -------------------------------------- pills & chips */

export type StageTone =
  | { stage: 1 | 2 | 3 | 4 | 5 }
  | { tone: "success" | "warning" | "danger" | "info" | "neutral" };

export function StagePill({
  label,
  ...toneProps
}: { label: string } & StageTone) {
  const tone =
    "stage" in toneProps
      ? `stage-${toneProps.stage}`
      : toneProps.tone;
  return (
    <span className={`cmp-pill cmp-pill-${tone}`}>
      <span className="cmp-pill-dot" />
      {label}
    </span>
  );
}

export function RecordChip({
  name,
  logoSrc,
  onClick,
}: {
  name: string;
  logoSrc?: string;
  onClick?: () => void;
}) {
  return (
    <button type="button" className="cmp-chip" onClick={onClick}>
      {logoSrc ? (
        <img className="cmp-chip-logo" src={logoSrc} alt="" />
      ) : (
        <span className={`cmp-chip-tile cmp-hue-${hueIndex(name)}`}>
          {initialsOf(name).slice(0, 1)}
        </span>
      )}
      <span className="cmp-chip-name">{name}</span>
    </button>
  );
}

/* ----------------------------------------- empty text */

export function InlineEmptyText({ children }: { children: ReactNode }) {
  return <p className="cmp-empty-inline">{children}</p>;
}

export function EmptyStateFull({
  headline,
  copy,
  ctaLabel,
  onCta,
}: {
  headline: string;
  copy: string;
  ctaLabel?: string;
  onCta?: () => void;
}) {
  return (
    <div className="cmp-empty-full">
      {/* Original line illustration drawn for this product:
          an open tray with a rising marker. */}
      <svg
        className="cmp-empty-art"
        width="120"
        height="84"
        viewBox="0 0 120 84"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <rect x="30" y="10" width="60" height="46" rx="8" />
        <circle cx="60" cy="33" r="11" />
        <path d="M60 27.5v11M54.5 33h11" />
        <path d="M42 68h36" />
      </svg>
      <h3 className="cmp-empty-headline">{headline}</h3>
      <p className="cmp-empty-copy">{copy}</p>
      {ctaLabel && <PrimaryButton onClick={onCta}>{ctaLabel}</PrimaryButton>}
    </div>
  );
}

/* ------------------------------------------- icon rail */

export interface RailItem {
  id: string;
  label: string;
  icon: IconName;
  badge?: number;
  dot?: boolean;
}

export function IconRail({
  items,
  footItems,
  activeId,
  onSelect,
  onContextMenuItem,
}: {
  items: RailItem[];
  footItems?: RailItem[];
  activeId?: string;
  onSelect?: (id: string, e: React.MouseEvent) => void;
  onContextMenuItem?: (id: string, e: React.MouseEvent) => void;
}) {
  const renderItem = (item: RailItem) => (
    <button
      key={item.id}
      type="button"
      className={`cmp-rail-item${item.id === activeId ? " cmp-rail-active" : ""}`}
      aria-label={item.label}
      aria-current={item.id === activeId ? "page" : undefined}
      onClick={(e) => onSelect?.(item.id, e)}
      onContextMenu={
        onContextMenuItem ? (e) => onContextMenuItem(item.id, e) : undefined
      }
    >
      <Icon name={item.icon} size={20} />
      {item.badge != null && item.badge > 0 ? (
        <span className="cmp-rail-badge">{item.badge > 99 ? "99+" : item.badge}</span>
      ) : item.dot ? (
        <span className="cmp-rail-dot" />
      ) : null}
      {/* The rail is icon-only (card 1): the surface's name
          rides in a tooltip shown on hover and keyboard
          focus — never a native title, which would double
          up with it. */}
      <span className="cmp-rail-tip" role="tooltip">
        {item.label}
      </span>
    </button>
  );
  return (
    <nav className="cmp-rail" aria-label="Surfaces">
      <div className="cmp-rail-group">{items.map(renderItem)}</div>
      {footItems && footItems.length > 0 && (
        <div className="cmp-rail-group cmp-rail-foot">{footItems.map(renderItem)}</div>
      )}
    </nav>
  );
}

/* ---------------------------------- workspace switcher */

export interface WorkspaceOption {
  id: string;
  name: string;
}

export function WorkspaceSwitcher({
  name,
  workspaces,
  currentId,
  onSelect,
}: {
  name: string;
  workspaces?: WorkspaceOption[];
  currentId?: string;
  onSelect?: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open ]);
  return (
    <div className="cmp-switcher" ref={ref}>
      <button
        type="button"
        className="cmp-switcher-main"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <span className={`cmp-switcher-tile cmp-hue-${hueIndex(name)}`}>
          {initialsOf(name).slice(0, 1)}
        </span>
        <span className="cmp-switcher-name">{name}</span>
        <Icon name="chevron-down" size={14} />
      </button>
      {open && workspaces && (
        <div className="cmp-switcher-menu" role="listbox" aria-label="Workspaces">
          {workspaces.map((w) => (
            <button
              key={w.id}
              type="button"
              role="option"
              aria-selected={w.id === currentId}
              className={`cmp-switcher-option${w.id === currentId ? " cmp-switcher-current" : ""}`}
              onClick={() => {
                setOpen(false);
                onSelect?.(w.id);
              }}
            >
              <span className={`cmp-switcher-tile cmp-hue-${hueIndex(w.name)}`}>
                {initialsOf(w.name).slice(0, 1)}
              </span>
              <span className="cmp-switcher-name">{w.name}</span>
              {w.id === currentId && <Icon name="check" size={14} />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/* --------------------------------------- sidebar lists */

export interface SidebarListItem {
  id: string;
  label: string;
  icon?: IconName;
  badge?: number;
}

export interface SidebarGroup {
  title?: string;
  items: SidebarListItem[];
  emptyText?: string;
}

export function SidebarGroups({
  groups,
  activeId,
  onSelect,
  onContextMenuItem,
}: {
  groups: SidebarGroup[];
  activeId?: string;
  onSelect?: (id: string, e: React.MouseEvent) => void;
  onContextMenuItem?: (id: string, e: React.MouseEvent) => void;
}) {
  return (
    <>
      {groups.map((group, gi) => (
        <div className="cmp-side-group" key={gi}>
          {group.title && <div className="cmp-side-group-title">{group.title}</div>}
          {group.items.length === 0 && group.emptyText ? (
            <InlineEmptyText>{group.emptyText}</InlineEmptyText>
          ) : (
            group.items.map((item) => (
              <button
                key={item.id}
                type="button"
                className={`cmp-side-row${item.id === activeId ? " cmp-side-active" : ""}`}
                aria-current={item.id === activeId ? "page" : undefined}
                onClick={(e) => onSelect?.(item.id, e)}
                onContextMenu={
                  onContextMenuItem ? (e) => onContextMenuItem(item.id, e) : undefined
                }
              >
                {item.icon && <Icon name={item.icon} size={16} />}
                <span className="cmp-side-label">{item.label}</span>
                {item.badge != null && item.badge > 0 && (
                  <span className="cmp-side-badge">{item.badge}</span>
                )}
              </button>
            ))
          )}
        </div>
      ))}
    </>
  );
}

export function PaneSidebar({
  title,
  createLabel,
  onCreate,
  groups,
  activeId,
  onSelect,
  onContextMenuItem,
  children,
}: {
  title: string;
  createLabel?: string;
  onCreate?: () => void;
  groups: SidebarGroup[];
  activeId?: string;
  onSelect?: (id: string, e: React.MouseEvent) => void;
  onContextMenuItem?: (id: string, e: React.MouseEvent) => void;
  children?: ReactNode;
}) {
  return (
    <div className="cmp-pane-sidebar">
      <div className="cmp-pane-head-row">
        <span className="cmp-pane-title">
          {title}
          <Icon name="chevron-down" size={14} />
        </span>
        {createLabel && (
          <CreateAffordance variant="split" label={createLabel} onCreate={onCreate} />
        )}
      </div>
      <SidebarGroups
        groups={groups}
        activeId={activeId}
        onSelect={onSelect}
        onContextMenuItem={onContextMenuItem}
      />
      {children}
    </div>
  );
}

export function SettingsSidebar({
  groups,
  activeId,
  onSelect,
}: {
  groups: SidebarGroup[];
  activeId?: string;
  onSelect?: (id: string) => void;
}) {
  return (
    <div className="cmp-pane-sidebar cmp-settings-sidebar">
      <SidebarGroups groups={groups} activeId={activeId} onSelect={onSelect} />
    </div>
  );
}

/* --------------------------------------------- top bar */

export function TopBar({
  icon,
  title,
  createLabel,
  onCreate,
  actions,
}: {
  icon?: IconName;
  title: string;
  createLabel?: string;
  onCreate?: () => void;
  actions?: ReactNode;
}) {
  return (
    <div className="cmp-topbar">
      <span className="cmp-topbar-title">
        {icon && <Icon name={icon} size={17} />}
        {title}
      </span>
      <span className="cmp-topbar-actions">
        {actions}
        {createLabel && (
          <PrimaryButton icon="plus" onClick={onCreate}>
            {createLabel}
          </PrimaryButton>
        )}
      </span>
    </div>
  );
}

/* ----------------------------------------- breadcrumb */

export interface Crumb {
  label: string;
  onClick?: () => void;
}

export function BreadcrumbTrail({
  segments,
  counter,
}: {
  segments: Crumb[];
  counter?: { index: number; total: number };
}) {
  return (
    <nav className="cmp-crumbs" aria-label="Breadcrumb">
      {segments.map((seg, i) => {
        const last = i === segments.length - 1;
        return (
          <span className="cmp-crumb-wrap" key={i}>
            {i > 0 && <span className="cmp-crumb-sep">/</span>}
            {last ? (
              <span className="cmp-crumb cmp-crumb-current" aria-current="page">
                {seg.label}
                {counter && (
                  <span className="cmp-crumb-counter">
                    ({counter.index}/{counter.total})
                  </span>
                )}
              </span>
            ) : (
              <button type="button" className="cmp-crumb" onClick={seg.onClick}>
                {seg.label}
              </button>
            )}
          </span>
        );
      })}
    </nav>
  );
}

/* ---------------------------------------- record tabs */

export interface RecordTab {
  id: string;
  label: string;
}

export function RecordTabBar({
  tabs,
  activeId,
  onSelect,
}: {
  tabs: RecordTab[];
  activeId: string;
  onSelect?: (id: string) => void;
}) {
  return (
    <div className="cmp-tabbar" role="tablist">
      {tabs.map((tab) => (
        <button
          key={tab.id}
          type="button"
          role="tab"
          aria-selected={tab.id === activeId}
          className={`cmp-tab${tab.id === activeId ? " cmp-tab-active" : ""}`}
          onClick={() => onSelect?.(tab.id)}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}

/* ------------------------------------- create menu modal */

export interface CreateType {
  id: string;
  name: string;
  description: string;
  icon: IconName;
}

export function CreateMenuModal({
  open,
  types,
  onClose,
  onPick,
}: {
  open: boolean;
  types: CreateType[];
  onClose: () => void;
  // The reference behaviour distinguishes the two pick paths:
  // a mouse click on a row creates immediately, while keyboard
  // selection only selects and the confirm action creates.
  onPick: (type: CreateType, via: "click" | "confirm") => void;
}) {
  const [query, setQuery] = useState("");
  const [order, setOrder] = useState<CreateType[]>(types);
  const [selectedId, setSelectedId] = useState<string>(types[0]?.id ?? "");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setOrder(types);
      setSelectedId(types[0]?.id ?? "");
      const t = window.setTimeout(() => inputRef.current?.focus(), 30);
      return () => window.clearTimeout(t);
    }
  }, [open, types]);

  if (!open) return null;

  const visible = order.filter((t) =>
    t.name.toLowerCase().includes(query.toLowerCase()),
  );
  const selected =
    visible.find((t) => t.id === selectedId) ?? visible[0];

  const bumpRecency = (type: CreateType) => {
    setOrder((prev) => [type, ...prev.filter((t) => t.id !== type.id)]);
  };

  const move = (delta: number) => {
    if (!selected || visible.length === 0) return;
    const idx = visible.findIndex((t) => t.id === selected.id);
    const next = visible[(idx + delta + visible.length) % visible.length];
    setSelectedId(next.id);
  };

  return (
    <div
      className="cmp-modal-scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="cmp-modal"
        role="dialog"
        aria-modal="true"
        aria-label="Create"
        onKeyDown={(e) => {
          if (e.key === "Escape") onClose();
          if (e.key === "ArrowDown") {
            e.preventDefault();
            move(1);
          }
          if (e.key === "ArrowUp") {
            e.preventDefault();
            move(-1);
          }
          if (e.key === "Enter" && selected) {
            bumpRecency(selected);
            onPick(selected, "confirm");
          }
        }}
      >
        <div className="cmp-modal-search">
          <Icon name="search" size={16} />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              const first = order.find((t) =>
                t.name.toLowerCase().includes(e.target.value.toLowerCase()),
              );
              if (first) setSelectedId(first.id);
            }}
            placeholder="Search create options"
            aria-label="Search create options"
          />
        </div>
        <div className="cmp-modal-body">
          <ul className="cmp-modal-list" role="listbox" aria-label="Create types">
            {visible.map((t) => (
              <li key={t.id}>
                <button
                  type="button"
                  role="option"
                  aria-selected={selected?.id === t.id}
                  className={`cmp-modal-row${selected?.id === t.id ? " cmp-modal-selected" : ""}`}
                  onMouseEnter={() => setSelectedId(t.id)}
                  onClick={() => {
                    bumpRecency(t);
                    onPick(t, "click");
                  }}
                >
                  <Icon name={t.icon} size={16} />
                  {t.name}
                </button>
              </li>
            ))}
            {visible.length === 0 && (
              <li>
                <InlineEmptyText>No types match your search</InlineEmptyText>
              </li>
            )}
          </ul>
          <div className="cmp-modal-preview">
            {selected ? (
              <>
                <span className="cmp-modal-preview-icon">
                  <Icon name={selected.icon} size={22} />
                </span>
                <p className="cmp-modal-preview-name">{selected.name}</p>
                <p className="cmp-modal-preview-desc">{selected.description}</p>
              </>
            ) : (
              <InlineEmptyText>Nothing selected</InlineEmptyText>
            )}
          </div>
        </div>
        <div className="cmp-modal-foot">
          <span className="cmp-modal-hints">
            <kbd>↑↓</kbd> navigate · <kbd>Enter</kbd> create · <kbd>Esc</kbd> close
          </span>
          <PrimaryButton
            disabled={!selected}
            onClick={() => {
              if (selected) {
                bumpRecency(selected);
                onPick(selected, "confirm");
              }
            }}
          >
            {selected ? `Create ${selected.name}` : "Create"}
          </PrimaryButton>
        </div>
      </div>
    </div>
  );
}

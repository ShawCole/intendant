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
  | "code"
  | "globe"
  | "phone"
  | "mic"
  | "send"
  | "heart"
  | "heart-filled"
  | "chevron-left"
  | "star"
  | "star-filled"
  | "type"
  | "hash"
  | "clock"
  | "link";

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
  globe: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3c2.7 2.6 4 5.6 4 9s-1.3 6.4-4 9c-2.7-2.6-4-5.6-4-9s1.3-6.4 4-9z" />
    </>
  ),
  phone: (
    <path d="M5 4h4l1.5 4.5L8 10a12 12 0 0 0 6 6l1.5-2.5L20 15v4a1.5 1.5 0 0 1-1.6 1.5C10.5 20 4 13.5 3.5 5.6A1.5 1.5 0 0 1 5 4z" />
  ),
  mic: (
    <>
      <rect x="9" y="3" width="6" height="11" rx="3" />
      <path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3" />
    </>
  ),
  send: <path d="M20 4L10.5 13.5M20 4l-6.5 16-3-6.5L4 10.5z" />,
  heart: (
    <path d="M12 20s-7.2-4.6-9.3-9A5.2 5.2 0 0 1 12 6.4 5.2 5.2 0 0 1 21.3 11c-2.1 4.4-9.3 9-9.3 9z" />
  ),
  "heart-filled": (
    <path
      d="M12 20s-7.2-4.6-9.3-9A5.2 5.2 0 0 1 12 6.4 5.2 5.2 0 0 1 21.3 11c-2.1 4.4-9.3 9-9.3 9z"
      fill="currentColor"
    />
  ),
  "chevron-left": <path d="M14.5 5l-7 7 7 7" />,
  star: (
    <path d="M12 4l2.3 4.9 5.3.6-3.9 3.6 1 5.2L12 15.7l-4.7 2.6 1-5.2-3.9-3.6 5.3-.6z" />
  ),
  "star-filled": (
    <path
      d="M12 4l2.3 4.9 5.3.6-3.9 3.6 1 5.2L12 15.7l-4.7 2.6 1-5.2-3.9-3.6 5.3-.6z"
      fill="currentColor"
    />
  ),
  type: <path d="M5 5.5V4h14v1.5M12 4v16M9 20h6" />,
  hash: <path d="M9.5 4L7 20M17 4l-2.5 16M4.5 9h16M3.5 15h16" />,
  clock: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 2" />
    </>
  ),
  link: (
    <>
      <path d="M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1.5 1.5" />
      <path d="M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1.5-1.5" />
    </>
  ),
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
  /** "alert" (default) is the unread form — a red count.
      "count" is a neutral census count (object totals). */
  badgeTone?: "alert" | "count";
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
  onDragStartItem,
}: {
  groups: SidebarGroup[];
  activeId?: string;
  onSelect?: (id: string, e: React.MouseEvent) => void;
  onContextMenuItem?: (id: string, e: React.MouseEvent) => void;
  /** Drag-to-split source (Stage 1.2): a press on a row may
      become a drag; the shell decides what the drag means. */
  onDragStartItem?: (id: string, label: string, e: React.PointerEvent) => void;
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
                onPointerDown={
                  onDragStartItem
                    ? (e) => onDragStartItem(item.id, item.label, e)
                    : undefined
                }
                onContextMenu={
                  onContextMenuItem ? (e) => onContextMenuItem(item.id, e) : undefined
                }
              >
                {item.icon && <Icon name={item.icon} size={16} />}
                <span className="cmp-side-label">{item.label}</span>
                {item.badge != null && item.badge > 0 && (
                  <span
                    className={`cmp-side-badge${item.badgeTone === "count" ? " cmp-side-badge-count" : ""}`}
                  >
                    {item.badge}
                  </span>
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

/* ============================================================
   Stage 2 — the CRM core loop (build cards 18–38).

   Everything in this section is metadata-driven: tables,
   boards, record pages, forms and sidebars are generated from
   Field Definitions (the metadata registry's object model),
   never hand-built per object type. One object model, learned
   once — a new object type is a registry entry, not a new
   interface.

   The field-type catalogue is the registry's full list:
   21 types (9 basic, 5 composite, 7 special) plus the 4
   developer-catalogue types. Renderings for Rating, Full
   Name, Morph Relation, Structured JSON and Array have no
   visual evidence in either reference library; they are built
   from the registry's value domains and are provisional
   (graded against the spec text, per card 26).
   ============================================================ */

/* --------------------------------------- field metadata */

export type FieldTypeName =
  | "Text"
  | "Number"
  | "Boolean"
  | "Date"
  | "DateTime"
  | "Currency"
  | "Rating"
  | "Select"
  | "MultiSelect"
  | "FullName"
  | "Address"
  | "Emails"
  | "Phones"
  | "Links"
  | "Relation"
  | "MorphRelation"
  | "Files"
  | "Json"
  | "Array"
  | "RichText"
  | "Actor"
  /* developer catalogue */
  | "UniqueId"
  | "BigNumber"
  | "Position"
  | "SearchVector";

export interface FieldOption {
  value: string;
  label: string;
  /** Stage tone 1–5 for stage-like selects (card 14). */
  stage?: 1 | 2 | 3 | 4 | 5;
}

export interface FieldDef {
  id: string;
  label: string;
  type: FieldTypeName;
  options?: FieldOption[];
  /** Field-group membership on the record page (card 25). */
  group?: string;
  /** Links kind: "domain" stores/renders the bare host. */
  linkKind?: "url" | "domain";
}

export interface RecordData {
  id: string;
  values: Record<string, unknown>;
}

export interface LinkedRecord {
  id: string;
  name: string;
}

/** The record's title: the value of its title field, as text. */
export function recordTitle(
  record: RecordData,
  titleFieldId: string,
): string {
  const v = record.values[titleFieldId];
  if (typeof v === "string" && v) return v;
  if (Array.isArray(v) && v.length > 0) {
    const first = v[0];
    if (first && typeof first === "object" && "name" in first) {
      return String((first as { name?: unknown }).name ?? "");
    }
  }
  if (v && typeof v === "object" && "name" in (v as Record<string, unknown>)) {
    return String((v as Record<string, unknown>).name ?? "");
  }
  return record.id;
}

export function isEmptyValue(v: unknown): boolean {
  return (
    v === null ||
    v === undefined ||
    v === "" ||
    (Array.isArray(v) && v.length === 0)
  );
}

/* ------------------------------------- value formatting */

export function formatCurrency(v: unknown): string {
  if (typeof v === "number") return String(v);
  if (v && typeof v === "object") {
    const o = v as { micros?: number; amount?: number; code?: string };
    const major =
      typeof o.micros === "number"
        ? o.micros / 1_000_000
        : typeof o.amount === "number"
          ? o.amount
          : null;
    if (major === null) return "";
    const code = o.code ?? "USD";
    try {
      return new Intl.NumberFormat("en-US", {
        style: "currency",
        currency: code,
        maximumFractionDigits: major % 1 === 0 ? 0 : 2,
      }).format(major);
    } catch {
      return `${code} ${major}`;
    }
  }
  return "";
}

export function formatDateValue(v: unknown, withTime: boolean): string {
  if (v === null || v === undefined || v === "") return "";
  const d =
    typeof v === "number"
      ? new Date(v)
      : typeof v === "string"
        ? new Date(v)
        : null;
  if (!d || Number.isNaN(d.getTime())) return String(v);
  return withTime
    ? d.toLocaleString("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
        hour: "numeric",
        minute: "2-digit",
      })
    : d.toLocaleDateString("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
      });
}

function optionLabel(field: FieldDef, value: string): string {
  return field.options?.find((o) => o.value === value)?.label ?? value;
}

function optionStage(field: FieldDef, value: string): 1 | 2 | 3 | 4 | 5 {
  const found = field.options?.find((o) => o.value === value)?.stage;
  if (found) return found;
  const idx = field.options?.findIndex((o) => o.value === value) ?? -1;
  return ((((idx < 0 ? 0 : idx) % 5) + 1) as 1 | 2 | 3 | 4 | 5);
}

function asStringList(v: unknown): string[] {
  if (Array.isArray(v)) return v.map((x) => String(x));
  if (typeof v === "string" && v) return [v];
  return [];
}

function asLinks(v: unknown): { label: string; href?: string }[] {
  if (Array.isArray(v)) {
    return v.map((x) => {
      if (x && typeof x === "object") {
        const o = x as { url?: string; domain?: string; label?: string };
        return { label: o.domain ?? o.label ?? o.url ?? "", href: o.url };
      }
      return { label: String(x) };
    });
  }
  if (v && typeof v === "object") {
    const o = v as { url?: string; domain?: string };
    return [{ label: o.domain ?? o.url ?? "", href: o.url }];
  }
  if (typeof v === "string" && v) return [{ label: v }];
  return [];
}

function asLinkedRecords(v: unknown): LinkedRecord[] {
  if (Array.isArray(v)) {
    return v
      .map((x) => {
        if (x && typeof x === "object") {
          const o = x as { id?: string; name?: string };
          if (o.id) return { id: o.id, name: o.name ?? o.id };
        }
        return null;
      })
      .filter((x): x is LinkedRecord => x !== null);
  }
  if (v && typeof v === "object") {
    const o = v as { id?: string; name?: string };
    if (o.id) return [{ id: o.id, name: o.name ?? o.id }];
  }
  return [];
}

/* ----------------------------------- field value render */

/** Renders one field value in its type's rendered form
    (cards 18/22/26 share this single renderer). Empty values
    render nothing — the placeholder is the row's business
    (card 26), the blank cell is the table's. */
export function FieldValue({
  field,
  value,
  onOpenRecord,
}: {
  field: FieldDef;
  value: unknown;
  onOpenRecord?: (id: string) => void;
}) {
  if (isEmptyValue(value)) return null;
  switch (field.type) {
    case "Select":
      return (
        <StagePill
          label={optionLabel(field, String(value))}
          stage={optionStage(field, String(value))}
        />
      );
    case "MultiSelect":
      return (
        <span className="cmp-value-list">
          {asStringList(value).map((v) => (
            <StagePill
              key={v}
              label={optionLabel(field, v)}
              stage={optionStage(field, v)}
            />
          ))}
        </span>
      );
    case "Links":
      return (
        <span className="cmp-value-list">
          {asLinks(value).map((l, i) => (
            <span className="cmp-link-chip" key={i}>
              <Icon name="globe" size={12} />
              {l.label}
            </span>
          ))}
        </span>
      );
    case "Emails":
      return (
        <span className="cmp-value-list">
          {asStringList(value).map((e) => (
            <span className="cmp-link-chip" key={e}>
              <Icon name="mail" size={12} />
              {e}
            </span>
          ))}
        </span>
      );
    case "Phones":
      return (
        <span className="cmp-value-list">
          {asStringList(value).map((p) => (
            <span className="cmp-link-chip" key={p}>
              <Icon name="phone" size={12} />
              {p}
            </span>
          ))}
        </span>
      );
    case "Relation":
    case "MorphRelation":
      return (
        <span className="cmp-value-list">
          {asLinkedRecords(value).map((r) => (
            <RecordChip
              key={r.id}
              name={r.name}
              onClick={onOpenRecord ? () => onOpenRecord(r.id) : undefined}
            />
          ))}
        </span>
      );
    case "Currency":
      return <span>{formatCurrency(value)}</span>;
    case "Date":
      return <span>{formatDateValue(value, false)}</span>;
    case "DateTime":
      return <span>{formatDateValue(value, true)}</span>;
    case "Boolean":
      return value ? (
        <Icon name="check" size={14} />
      ) : (
        <span className="cmp-value-false">—</span>
      );
    case "Rating": {
      const n = typeof value === "number" ? value : 0;
      return (
        <span className="cmp-rating" aria-label={`${n} of 5`}>
          {[1, 2, 3, 4, 5].map((i) => (
            <Icon
              key={i}
              name={i <= n ? "star-filled" : "star"}
              size={13}
            />
          ))}
        </span>
      );
    }
    case "Actor":
      return (
        <span className="cmp-actor">
          <Avatar name={String(value)} size="inline" />
          {String(value)}
        </span>
      );
    case "FullName": {
      if (value && typeof value === "object") {
        const o = value as { first?: string; last?: string };
        return <span>{[o.first, o.last].filter(Boolean).join(" ")}</span>;
      }
      return <span>{String(value)}</span>;
    }
    case "Address": {
      if (value && typeof value === "object") {
        const o = value as Record<string, unknown>;
        const parts = [o.street, o.city, o.region, o.postal, o.country]
          .filter(Boolean)
          .map(String);
        return <span>{parts.join(", ")}</span>;
      }
      return <span>{String(value)}</span>;
    }
    case "Files":
      return (
        <span className="cmp-value-list">
          {asStringList(
            Array.isArray(value)
              ? value.map((f) =>
                  f && typeof f === "object"
                    ? String((f as { name?: string }).name ?? "")
                    : String(f),
                )
              : value,
          ).map((name) => (
            <span className="cmp-link-chip" key={name}>
              <Icon name="document" size={12} />
              {name}
            </span>
          ))}
        </span>
      );
    case "Array":
      return <span>{asStringList(value).join(", ")}</span>;
    case "Json":
      return (
        <code className="cmp-json">
          {typeof value === "string" ? value : JSON.stringify(value)}
        </code>
      );
    case "RichText":
      return <RichTextBody text={String(value)} />;
    case "Number":
    case "BigNumber":
      return <span>{String(value)}</span>;
    default:
      return <span>{String(value)}</span>;
  }
}

/** Plain-text form of a value, for sorting and filtering. */
export function valueText(field: FieldDef, value: unknown): string {
  if (isEmptyValue(value)) return "";
  switch (field.type) {
    case "Select":
      return optionLabel(field, String(value));
    case "Currency": {
      if (value && typeof value === "object") {
        const o = value as { micros?: number; amount?: number };
        return String(o.micros ?? o.amount ?? "");
      }
      return String(value);
    }
    case "Date":
    case "DateTime":
      return formatDateValue(value, field.type === "DateTime");
    default:
      return String(value);
  }
}

export function compareValues(
  field: FieldDef,
  a: unknown,
  b: unknown,
): number {
  const ea = isEmptyValue(a);
  const eb = isEmptyValue(b);
  if (ea && eb) return 0;
  if (ea) return 1;
  if (eb) return -1;
  if (
    field.type === "Number" ||
    field.type === "BigNumber" ||
    field.type === "Rating"
  ) {
    return Number(a) - Number(b);
  }
  if (field.type === "Currency") {
    const num = (v: unknown) =>
      v && typeof v === "object"
        ? Number(
            (v as { micros?: number; amount?: number }).micros ??
              (v as { amount?: number }).amount ??
              0,
          )
        : Number(v);
    return num(a) - num(b);
  }
  if (field.type === "Date" || field.type === "DateTime") {
    const t = (v: unknown) =>
      typeof v === "number" ? v : new Date(String(v)).getTime();
    return t(a) - t(b);
  }
  return valueText(field, a).localeCompare(valueText(field, b));
}

/* ---------------------------------------- text input */
/* Card 30 — small label above a single-line field. The Text
   field's editor; also the form primitive for cards 35/36.
   Enter submits single-input creation forms (the product's
   standing rule) — forms own that behaviour, not this input. */

export function TextInput({
  label,
  value,
  onChange,
  placeholder,
  error,
  type = "text",
  autoFocus,
  onEnter,
}: {
  label?: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  error?: string;
  type?: string;
  autoFocus?: boolean;
  onEnter?: () => void;
}) {
  return (
    <label className="cmp-field-input">
      {label && <span className="cmp-field-label">{label}</span>}
      <input
        className={`cmp-input${error ? " cmp-input-error" : ""}`}
        type={type}
        value={value}
        placeholder={placeholder}
        autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={
          onEnter
            ? (e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  onEnter();
                }
              }
            : undefined
        }
      />
      {error && <span className="cmp-field-error">{error}</span>}
    </label>
  );
}

/* --------------------------------------- search field */
/* Card 31 — one component, two placements: the settings
   placement and the in-context/pane placement. */

export function SearchField({
  value,
  onChange,
  placeholder = "Search…",
  placement = "pane",
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  placement?: "settings" | "pane";
}) {
  return (
    <span className={`cmp-search cmp-search-${placement}`}>
      <Icon name="search" size={14} />
      <input
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        onChange={(e) => onChange(e.target.value)}
      />
    </span>
  );
}

/* ---------------------------------------- select field */
/* Card 33 — the Select field's editor, in its three evidenced
   forms: the create-panel select, the pill select, and the
   settings label-left / dropdown-right row. Options come from
   the field definition; a value outside the definition
   cannot be entered. */

export function SelectField({
  label,
  value,
  options,
  onChange,
  variant = "panel",
  placeholder = "Select…",
}: {
  label?: string;
  value: string | null;
  options: FieldOption[];
  onChange: (v: string | null) => void;
  variant?: "panel" | "pill" | "settings";
  placeholder?: string;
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

  const current = options.find((o) => o.value === value) ?? null;

  const list = open && (
    <div className="cmp-select-list" role="listbox">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="option"
          aria-selected={o.value === value}
          className={`cmp-select-option${o.value === value ? " cmp-select-current" : ""}`}
          onClick={() => {
            onChange(o.value);
            setOpen(false);
          }}
        >
          <span>{o.label}</span>
          {o.value === value && <Icon name="check" size={13} />}
        </button>
      ))}
      {options.length === 0 && (
        <span className="cmp-select-empty">No options defined</span>
      )}
    </div>
  );

  if (variant === "settings") {
    return (
      <div className="cmp-settings-row">
        <span className="cmp-settings-row-label">{label}</span>
        <div className="cmp-select" ref={ref}>
          <button
            type="button"
            className="cmp-select-main"
            aria-haspopup="listbox"
            aria-expanded={open}
            onClick={() => setOpen((v) => !v)}
          >
            <span>{current?.label ?? placeholder}</span>
            <Icon name="chevron-down" size={13} />
          </button>
          {list}
        </div>
      </div>
    );
  }

  if (variant === "pill") {
    return (
      <div className="cmp-select cmp-select-pillwrap" ref={ref}>
        <button
          type="button"
          className="cmp-select-pillbtn"
          aria-haspopup="listbox"
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
        >
          {current ? (
            <StagePill
              label={current.label}
              stage={current.stage ?? 3}
            />
          ) : (
            <span className="cmp-select-placeholder">{placeholder}</span>
          )}
          <Icon name="chevron-down" size={13} />
        </button>
        {list}
      </div>
    );
  }

  return (
    <label className="cmp-field-input">
      {label && <span className="cmp-field-label">{label}</span>}
      <div className="cmp-select" ref={ref}>
        <button
          type="button"
          className="cmp-select-main"
          aria-haspopup="listbox"
          aria-expanded={open}
          onClick={() => setOpen((v) => !v)}
        >
          <span className={current ? "" : "cmp-select-placeholder"}>
            {current?.label ?? placeholder}
          </span>
          <Icon name="chevron-down" size={13} />
        </button>
        {list}
      </div>
    </label>
  );
}

/* ---------------------------------------- field editor */
/* The typed editors behind cards 26 and 35: one editor per
   field type, writing through the same validation as the
   field's value domain. Editors for types with no evidenced
   editor are built from the value domains and are
   provisional (card 26's GAP). */

export function FieldEditor({
  field,
  value,
  onCommit,
  autoFocus,
}: {
  field: FieldDef;
  value: unknown;
  onCommit: (v: unknown) => void;
  autoFocus?: boolean;
}) {
  const [draft, setDraft] = useState<string>(() =>
    value === null || value === undefined ? "" : String(value),
  );
  useEffect(() => {
    setDraft(value === null || value === undefined ? "" : String(value));
  }, [value]);

  const text = (
    type: string,
    placeholder?: string,
    parse?: (s: string) => unknown,
  ) => (
    <input
      className="cmp-input cmp-input-inline"
      type={type}
      value={draft}
      placeholder={placeholder}
      autoFocus={autoFocus}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => onCommit(parse ? parse(draft) : draft)}
      onKeyDown={(e) => {
        if (e.key === "Enter") (e.target as HTMLInputElement).blur();
        if (e.key === "Escape") {
          setDraft(value === null || value === undefined ? "" : String(value));
          (e.target as HTMLInputElement).blur();
        }
      }}
    />
  );

  switch (field.type) {
    case "Select":
      return (
        <SelectField
          value={typeof value === "string" ? value : null}
          options={field.options ?? []}
          onChange={(v) => onCommit(v)}
          variant="panel"
        />
      );
    case "Boolean":
      return (
        <input
          type="checkbox"
          className="cmp-checkbox"
          checked={Boolean(value)}
          autoFocus={autoFocus}
          onChange={(e) => onCommit(e.target.checked)}
        />
      );
    case "Number":
    case "BigNumber":
      return text("number", undefined, (s) => (s === "" ? null : Number(s)));
    case "Date":
      return text("date", undefined, (s) => (s === "" ? null : s));
    case "DateTime":
      return text("datetime-local", undefined, (s) =>
        s === "" ? null : new Date(s).getTime(),
      );
    case "Currency": {
      const obj =
        value && typeof value === "object"
          ? (value as { micros?: number; code?: string })
          : null;
      const major =
        obj && typeof obj.micros === "number"
          ? String(obj.micros / 1_000_000)
          : typeof value === "number"
            ? String(value)
            : "";
      return (
        <span className="cmp-currency-edit">
          <span className="cmp-currency-code">{obj?.code ?? "USD"}</span>
          <input
            className="cmp-input cmp-input-inline"
            type="number"
            defaultValue={major}
            autoFocus={autoFocus}
            aria-label={field.label}
            onBlur={(e) =>
              onCommit(
                e.target.value === ""
                  ? null
                  : {
                      micros: Math.round(Number(e.target.value) * 1_000_000),
                      code: obj?.code ?? "USD",
                    },
              )
            }
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
            }}
          />
        </span>
      );
    }
    case "Rating": {
      const n = typeof value === "number" ? value : 0;
      return (
        <span className="cmp-rating cmp-rating-edit">
          {[1, 2, 3, 4, 5].map((i) => (
            <button
              key={i}
              type="button"
              aria-label={`${i} of 5`}
              onClick={() => onCommit(i === n ? null : i)}
            >
              <Icon name={i <= n ? "star-filled" : "star"} size={15} />
            </button>
          ))}
        </span>
      );
    }
    case "MultiSelect": {
      const chosen = asStringList(value);
      return (
        <span className="cmp-multiselect">
          {(field.options ?? []).map((o) => (
            <label key={o.value} className="cmp-multiselect-row">
              <input
                type="checkbox"
                checked={chosen.includes(o.value)}
                onChange={(e) =>
                  onCommit(
                    e.target.checked
                      ? [...chosen, o.value]
                      : chosen.filter((v) => v !== o.value),
                  )
                }
              />
              {o.label}
            </label>
          ))}
        </span>
      );
    }
    case "Emails":
    case "Phones":
    case "Array":
      return text("text", "Comma separated", (s) =>
        s.trim() === ""
          ? null
          : s
              .split(",")
              .map((x) => x.trim())
              .filter(Boolean),
      );
    case "Links":
      return text("text", "example.com", (s) =>
        s.trim() === "" ? null : { domain: s.trim() },
      );
    case "FullName":
      return text("text", "First Last", (s) => {
        const parts = s.trim().split(/\s+/);
        return s.trim() === ""
          ? null
          : { first: parts[0] ?? "", last: parts.slice(1).join(" ") };
      });
    case "Json":
      return (
        <textarea
          className="cmp-input cmp-input-inline cmp-json-edit"
          defaultValue={
            typeof value === "string"
              ? value
              : value
                ? JSON.stringify(value, null, 2)
                : ""
          }
          rows={3}
          autoFocus={autoFocus}
          aria-label={field.label}
          onBlur={(e) => {
            const s = e.target.value.trim();
            if (s === "") return onCommit(null);
            try {
              onCommit(JSON.parse(s));
            } catch {
              onCommit(s);
            }
          }}
        />
      );
    case "RichText":
      return (
        <textarea
          className="cmp-input cmp-input-inline"
          defaultValue={typeof value === "string" ? value : ""}
          rows={3}
          autoFocus={autoFocus}
          aria-label={field.label}
          onBlur={(e) => onCommit(e.target.value || null)}
        />
      );
    default:
      return text("text");
  }
}

/* -------------------------------------------- view bar */
/* Card 20 — strip above a table or board: view chip with the
   permission-filtered record count at left; Filter, Sort and
   Options buttons at right. The menus' contents were never
   opened in either reference library (gap): they are built
   from the behaviour contracts — filter operators from the
   registry's per-type operator table — and are PROVISIONAL,
   graded against the spec text (card 20's GAP). */

export interface ViewFilter {
  fieldId: string;
  op: string;
  value: string;
}

export interface ViewSort {
  fieldId: string;
  dir: "asc" | "desc";
}

export interface ViewState {
  filters: ViewFilter[];
  sort: ViewSort | null;
  hiddenFieldIds: string[];
}

/** Filter operators per field type (the registry's operator
    table, reduced to the operators the UI offers). */
export function filterOperators(type: FieldTypeName): { op: string; label: string; needsValue: boolean }[] {
  switch (type) {
    case "Number":
    case "BigNumber":
    case "Currency":
    case "Rating":
      return [
        { op: "eq", label: "is", needsValue: true },
        { op: "gt", label: "is greater than", needsValue: true },
        { op: "lt", label: "is less than", needsValue: true },
        { op: "empty", label: "is empty", needsValue: false },
        { op: "notempty", label: "is not empty", needsValue: false },
      ];
    case "Select":
    case "Actor":
      return [
        { op: "is", label: "is", needsValue: true },
        { op: "isnot", label: "is not", needsValue: true },
        { op: "empty", label: "is empty", needsValue: false },
        { op: "notempty", label: "is not empty", needsValue: false },
      ];
    case "Boolean":
      return [
        { op: "istrue", label: "is true", needsValue: false },
        { op: "isfalse", label: "is false", needsValue: false },
      ];
    case "Date":
    case "DateTime":
      return [
        { op: "before", label: "is before", needsValue: true },
        { op: "after", label: "is after", needsValue: true },
        { op: "empty", label: "is empty", needsValue: false },
        { op: "notempty", label: "is not empty", needsValue: false },
      ];
    default:
      return [
        { op: "contains", label: "contains", needsValue: true },
        { op: "eq", label: "is", needsValue: true },
        { op: "empty", label: "is empty", needsValue: false },
        { op: "notempty", label: "is not empty", needsValue: false },
      ];
  }
}

function matchesFilter(field: FieldDef, record: RecordData, f: ViewFilter): boolean {
  const v = record.values[f.fieldId];
  const ops = filterOperators(field.type);
  const def = ops.find((o) => o.op === f.op) ?? ops[0];
  if (!def) return true;
  switch (def.op) {
    case "empty":
      return isEmptyValue(v);
    case "notempty":
      return !isEmptyValue(v);
    case "istrue":
      return v === true;
    case "isfalse":
      return v === false || v === null || v === undefined;
    case "gt":
      return compareValues(field, v, Number(f.value)) > 0;
    case "lt":
      return compareValues(field, v, Number(f.value)) < 0;
    case "before":
      return compareValues(field, v, f.value) < 0;
    case "after":
      return compareValues(field, v, f.value) > 0;
    case "is":
      return valueText(field, v) === f.value;
    case "isnot":
      return valueText(field, v) !== f.value;
    case "contains":
      return valueText(field, v).toLowerCase().includes(f.value.toLowerCase());
    default:
      return valueText(field, v) === f.value;
  }
}

/** Applies a view (filters, then sort) to an already
    permission-filtered record set. Filtering always happens
    before ranking and counting — the counts every surface
    shows are counts of what survives this function. */
export function applyView(
  records: RecordData[],
  fields: FieldDef[],
  view: ViewState,
): RecordData[] {
  const byId = new Map(fields.map((f) => [f.id, f]));
  let out = records;
  for (const f of view.filters) {
    const field = byId.get(f.fieldId);
    if (field) out = out.filter((r) => matchesFilter(field, r, f));
  }
  if (view.sort) {
    const field = byId.get(view.sort.fieldId);
    if (field) {
      const dir = view.sort.dir === "asc" ? 1 : -1;
      out = [...out].sort(
        (a, b) => dir * compareValues(field, a.values[field.id], b.values[field.id]),
      );
    }
  }
  return out;
}

export function ViewBar({
  viewName,
  count,
  fields,
  view,
  onViewChange,
}: {
  viewName: string;
  count: number;
  fields: FieldDef[];
  view: ViewState;
  onViewChange: (v: ViewState) => void;
}) {
  const [menu, setMenu] = useState<"filter" | "sort" | "options" | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setMenu(null);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [menu]);

  const toggle = (m: "filter" | "sort" | "options") =>
    setMenu((cur) => (cur === m ? null : m));

  return (
    <div className="cmp-viewbar" ref={ref}>
      <span className="cmp-view-chip">
        <Icon name="document" size={13} />
        {viewName}
        <span className="cmp-view-count">{count}</span>
        <Icon name="chevron-down" size={13} />
      </span>
      <span className="cmp-view-actions">
        <button
          type="button"
          className={`cmp-view-btn${menu === "filter" ? " cmp-view-btn-open" : ""}`}
          onClick={() => toggle("filter")}
        >
          Filter
          {view.filters.length > 0 && (
            <span className="cmp-view-badge">{view.filters.length}</span>
          )}
        </button>
        <button
          type="button"
          className={`cmp-view-btn${menu === "sort" ? " cmp-view-btn-open" : ""}`}
          onClick={() => toggle("sort")}
        >
          Sort
          {view.sort && <span className="cmp-view-badge">1</span>}
        </button>
        <button
          type="button"
          className={`cmp-view-btn${menu === "options" ? " cmp-view-btn-open" : ""}`}
          onClick={() => toggle("options")}
        >
          Options
        </button>
      </span>

      {menu === "filter" && (
        <div className="cmp-view-menu cmp-view-menu-filter" role="menu">
          {view.filters.map((f, i) => {
            const field = fields.find((x) => x.id === f.fieldId);
            if (!field) return null;
            const ops = filterOperators(field.type);
            return (
              <div className="cmp-filter-row" key={i}>
                <span className="cmp-filter-field">{field.label}</span>
                <select
                  className="cmp-filter-op"
                  value={f.op}
                  aria-label="Operator"
                  onChange={(e) => {
                    const next = [...view.filters];
                    next[i] = { ...f, op: e.target.value };
                    onViewChange({ ...view, filters: next });
                  }}
                >
                  {ops.map((o) => (
                    <option key={o.op} value={o.op}>
                      {o.label}
                    </option>
                  ))}
                </select>
                {(ops.find((o) => o.op === f.op)?.needsValue ?? true) &&
                  (field.type === "Select" ? (
                    <select
                      className="cmp-filter-value"
                      value={f.value}
                      aria-label="Value"
                      onChange={(e) => {
                        const next = [...view.filters];
                        next[i] = { ...f, value: e.target.value };
                        onViewChange({ ...view, filters: next });
                      }}
                    >
                      <option value="">Choose…</option>
                      {(field.options ?? []).map((o) => (
                        <option key={o.value} value={o.label}>
                          {o.label}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <input
                      className="cmp-filter-value"
                      value={f.value}
                      aria-label="Value"
                      onChange={(e) => {
                        const next = [...view.filters];
                        next[i] = { ...f, value: e.target.value };
                        onViewChange({ ...view, filters: next });
                      }}
                    />
                  ))}
                <button
                  type="button"
                  className="cmp-filter-remove"
                  aria-label="Remove filter"
                  onClick={() =>
                    onViewChange({
                      ...view,
                      filters: view.filters.filter((_, j) => j !== i),
                    })
                  }
                >
                  <Icon name="x" size={12} />
                </button>
              </div>
            );
          })}
          <div className="cmp-filter-add">
            <select
              className="cmp-filter-pick"
              value=""
              aria-label="Add filter"
              onChange={(e) => {
                const field = fields.find((x) => x.id === e.target.value);
                if (!field) return;
                const op = filterOperators(field.type)[0];
                onViewChange({
                  ...view,
                  filters: [
                    ...view.filters,
                    { fieldId: field.id, op: op?.op ?? "contains", value: "" },
                  ],
                });
              }}
            >
              <option value="">+ Add filter…</option>
              {fields.map((f) => (
                <option key={f.id} value={f.id}>
                  {f.label}
                </option>
              ))}
            </select>
          </div>
        </div>
      )}

      {menu === "sort" && (
        <div className="cmp-view-menu" role="menu">
          {fields.map((f) => {
            const active = view.sort?.fieldId === f.id;
            return (
              <button
                key={f.id}
                type="button"
                className="cmp-view-menu-row"
                onClick={() =>
                  onViewChange({
                    ...view,
                    sort: active
                      ? view.sort?.dir === "asc"
                        ? { fieldId: f.id, dir: "desc" }
                        : null
                      : { fieldId: f.id, dir: "asc" },
                  })
                }
              >
                <span>{f.label}</span>
                {active && (
                  <span className="cmp-view-menu-state">
                    {view.sort?.dir === "asc" ? "A → Z" : "Z → A"}
                  </span>
                )}
              </button>
            );
          })}
          {view.sort && (
            <button
              type="button"
              className="cmp-view-menu-row cmp-view-menu-clear"
              onClick={() => onViewChange({ ...view, sort: null })}
            >
              Clear sort
            </button>
          )}
        </div>
      )}

      {menu === "options" && (
        <div className="cmp-view-menu" role="menu">
          <div className="cmp-view-menu-title">Fields shown</div>
          {fields.map((f) => {
            const hidden = view.hiddenFieldIds.includes(f.id);
            return (
              <label key={f.id} className="cmp-view-menu-row cmp-view-check">
                <input
                  type="checkbox"
                  checked={!hidden}
                  onChange={(e) =>
                    onViewChange({
                      ...view,
                      hiddenFieldIds: e.target.checked
                        ? view.hiddenFieldIds.filter((x) => x !== f.id)
                        : [...view.hiddenFieldIds, f.id],
                    })
                  }
                />
                {f.label}
              </label>
            );
          })}
        </div>
      )}
    </div>
  );
}

/* ------------------------------------- aggregate footer */
/* Card 19 — aggregates compute over the permission-filtered
   rows in the current view, never over records the actor
   cannot see; the count matches the view bar's count. */

export type AggregateKind = "count" | "sum" | "emptyPct";

export function aggregateFor(
  field: FieldDef,
  records: RecordData[],
  kind: AggregateKind,
): string {
  if (kind === "count") return `Count all ${records.length}`;
  if (kind === "emptyPct") {
    if (records.length === 0) return `Empty of ${field.label}`;
    const empty = records.filter((r) => isEmptyValue(r.values[field.id])).length;
    return `Empty of ${field.label} ${Math.round((empty / records.length) * 100)}%`;
  }
  // sum
  let total = 0;
  for (const r of records) {
    const v = r.values[field.id];
    if (field.type === "Currency") {
      if (v && typeof v === "object") {
        const o = v as { micros?: number; amount?: number; code?: string };
        total += (o.micros ?? (o.amount ?? 0) * 1_000_000) / 1_000_000;
        if (r === records[records.length - 1]) {
          return `${field.label} = Sum ${formatCurrency({ micros: Math.round(total * 1_000_000), code: o.code ?? "USD" })}`;
        }
      } else if (typeof v === "number") total += v;
    } else if (typeof v === "number") total += v;
  }
  return `${field.label} = Sum ${total}`;
}

export function AggregateFooter({
  fields,
  records,
}: {
  fields: FieldDef[];
  records: RecordData[];
}) {
  const [kinds, setKinds] = useState<Record<string, AggregateKind>>({});
  const [calcOpen, setCalcOpen] = useState(false);
  const defaultKind = (f: FieldDef): AggregateKind | null =>
    f.type === "Currency" || f.type === "Number" || f.type === "BigNumber"
      ? "sum"
      : f.type === "Links"
        ? "emptyPct"
        : null;

  return (
    <div className="cmp-aggbar">
      <span className="cmp-agg-cell cmp-agg-calc">
        <button
          type="button"
          className="cmp-agg-calc-btn"
          onClick={() => setCalcOpen((v) => !v)}
        >
          Calculate
          <Icon name="chevron-down" size={12} />
        </button>
        {calcOpen && (
          <span className="cmp-agg-calc-menu">
            <button
              type="button"
              onClick={() => {
                setKinds({});
                setCalcOpen(false);
              }}
            >
              Clear all
            </button>
          </span>
        )}
        <span className="cmp-agg-value">
          {aggregateFor(fields[0] ?? { id: "", label: "", type: "Text" }, records, "count")}
        </span>
      </span>
      {fields.slice(1).map((f) => {
        const kind = kinds[f.id] ?? defaultKind(f);
        return (
          <span className="cmp-agg-cell" key={f.id}>
            {kind ? (
              <button
                type="button"
                className="cmp-agg-value cmp-agg-value-btn"
                title="Remove calculation"
                onClick={() =>
                  setKinds((k) => ({ ...k, [f.id]: undefined as unknown as AggregateKind }))
                }
              >
                {aggregateFor(f, records, kind)}
              </button>
            ) : (
              <button
                type="button"
                className="cmp-agg-add"
                onClick={() =>
                  setKinds((k) => ({
                    ...k,
                    [f.id]:
                      f.type === "Currency" || f.type === "Number"
                        ? "sum"
                        : "emptyPct",
                  }))
                }
              >
                Add calculation
              </button>
            )}
          </span>
        );
      })}
    </div>
  );
}

/* -------------------------------------------- data table */
/* Card 18 — the metadata-driven table: columns, cell
   renderers, filters and sorting derive from the object's
   Field Definitions at runtime. The table is also the
   database surface: a database is one schema, and views are
   lenses over it. The checked-checkbox state has no visual
   evidence in either library; it is token-defined and
   flagged (card 18). */

export function DataTable({
  fields,
  records,
  titleFieldId,
  sort,
  onSortChange,
  selectedIds,
  onSelectionChange,
  onOpenRecord,
  onAddColumn,
  onAddRow,
  rowNumbers,
  loading,
  banner,
}: {
  fields: FieldDef[];
  records: RecordData[];
  titleFieldId: string;
  sort?: ViewSort | null;
  onSortChange?: (s: ViewSort | null) => void;
  selectedIds?: Set<string>;
  onSelectionChange?: (ids: Set<string>) => void;
  onOpenRecord?: (r: RecordData) => void;
  onAddColumn?: () => void;
  onAddRow?: () => void;
  rowNumbers?: boolean;
  loading?: boolean;
  banner?: ReactNode;
}) {
  const selectable = Boolean(onSelectionChange);
  const allSelected =
    selectable && records.length > 0 && records.every((r) => selectedIds?.has(r.id));

  const toggleAll = () => {
    if (!onSelectionChange) return;
    onSelectionChange(
      allSelected ? new Set() : new Set(records.map((r) => r.id)),
    );
  };
  const toggleOne = (id: string) => {
    if (!onSelectionChange || !selectedIds) return;
    const next = new Set(selectedIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    onSelectionChange(next);
  };
  const clickHeader = (f: FieldDef) => {
    if (!onSortChange) return;
    if (sort?.fieldId !== f.id) onSortChange({ fieldId: f.id, dir: "asc" });
    else if (sort.dir === "asc") onSortChange({ fieldId: f.id, dir: "desc" });
    else onSortChange(null);
  };

  return (
    <div className="cmp-table-wrap">
      {banner}
      <table className="cmp-table">
        <thead>
          <tr>
            {rowNumbers && <th className="cmp-table-num">#</th>}
            {selectable && (
              <th className="cmp-table-check">
                <input
                  type="checkbox"
                  checked={allSelected}
                  onChange={toggleAll}
                  aria-label="Select all rows"
                />
              </th>
            )}
            {fields.map((f) => (
              <th key={f.id} className="cmp-table-head">
                <button
                  type="button"
                  className="cmp-table-head-btn"
                  onClick={() => clickHeader(f)}
                >
                  <Icon name={FIELD_ICONS[f.type] ?? "document"} size={13} />
                  <span className="cmp-table-head-label">{f.label}</span>
                  {sort?.fieldId === f.id && (
                    <span className="cmp-table-sort">
                      {sort.dir === "asc" ? "↑" : "↓"}
                    </span>
                  )}
                </button>
              </th>
            ))}
            {onAddColumn && (
              <th className="cmp-table-addcol">
                <button
                  type="button"
                  className="cmp-table-addcol-btn"
                  onClick={onAddColumn}
                  aria-label="Add column"
                >
                  <Icon name="plus" size={14} />
                </button>
              </th>
            )}
          </tr>
        </thead>
        <tbody>
          {loading &&
            [0, 1, 2].map((i) => (
              <tr key={`skel-${i}`} className="cmp-table-skeleton-row">
                {rowNumbers && <td className="cmp-table-num" />}
                {selectable && <td className="cmp-table-check" />}
                {fields.map((f) => (
                  <td key={f.id}>
                    <span className="cmp-skeleton" />
                  </td>
                ))}
                {onAddColumn && <td />}
              </tr>
            ))}
          {!loading &&
            records.map((r, ri) => (
              <tr
                key={r.id}
                className={`cmp-table-row${selectedIds?.has(r.id) ? " cmp-table-row-selected" : ""}`}
              >
                {rowNumbers && <td className="cmp-table-num">{ri + 1}</td>}
                {selectable && (
                  <td className="cmp-table-check">
                    <input
                      type="checkbox"
                      checked={selectedIds?.has(r.id) ?? false}
                      onChange={() => toggleOne(r.id)}
                      aria-label={`Select ${recordTitle(r, titleFieldId)}`}
                    />
                  </td>
                )}
                {fields.map((f) => (
                  <td key={f.id} className="cmp-table-cell">
                    {f.id === titleFieldId ? (
                      <RecordChip
                        name={recordTitle(r, titleFieldId)}
                        onClick={onOpenRecord ? () => onOpenRecord(r) : undefined}
                      />
                    ) : (
                      <FieldValue
                        field={f}
                        value={r.values[f.id]}
                        onOpenRecord={(id) => {
                          const target = records.find((x) => x.id === id);
                          if (target && onOpenRecord) onOpenRecord(target);
                        }}
                      />
                    )}
                  </td>
                ))}
                {onAddColumn && <td />}
              </tr>
            ))}
        </tbody>
      </table>
      {onAddRow && (
        <CreateAffordance variant="row" label="New" onCreate={onAddRow} />
      )}
    </div>
  );
}

/* ------------------------------------------- board card */
/* Card 22 — a record rendered in miniature: its fields are
   the board view's configured fields, its chips are Links.
   Opening the card opens the record. */

export function BoardCard({
  record,
  fields,
  titleFieldId,
  onOpen,
  draggable,
  onDragStart,
}: {
  record: RecordData;
  fields: FieldDef[];
  titleFieldId: string;
  onOpen?: (r: RecordData) => void;
  draggable?: boolean;
  onDragStart?: (r: RecordData) => void;
}) {
  const shown = fields.filter((f) => f.id !== titleFieldId);
  return (
    <div
      className="cmp-board-card"
      draggable={draggable}
      onDragStart={onDragStart ? () => onDragStart(record) : undefined}
      onClick={onOpen ? () => onOpen(record) : undefined}
      role={onOpen ? "button" : undefined}
      tabIndex={onOpen ? 0 : undefined}
      onKeyDown={
        onOpen
          ? (e) => {
              if (e.key === "Enter") onOpen(record);
            }
          : undefined
      }
    >
      <div className="cmp-board-card-head">
        <span className="cmp-board-card-title">
          {recordTitle(record, titleFieldId)}
        </span>
        <span className="cmp-board-grip" aria-hidden="true">
          <Icon name="dots-vertical" size={13} />
        </span>
      </div>
      {shown.map((f) => {
        const v = record.values[f.id];
        if (isEmptyValue(v)) return null;
        return (
          <div className="cmp-board-field" key={f.id}>
            <span className="cmp-board-field-label">{f.label}</span>
            <FieldValue field={f} value={v} />
          </div>
        );
      })}
    </div>
  );
}

/* ------------------------------------------ kanban board */
/* Card 21 — a view over the same records as the table,
   grouped by a Select/Stage field. Changing a card's column
   changes that field's value: drag is the invocation this
   product ships (a build decision — whether the reference
   performs the change by drag is unconfirmed, gap #24);
   the same change is always available without drag by
   opening the record and editing the field there. */

export function KanbanBoard({
  groupField,
  records,
  cardFields,
  titleFieldId,
  onMove,
  onOpenRecord,
  onAddInColumn,
}: {
  groupField: FieldDef;
  records: RecordData[];
  cardFields: FieldDef[];
  titleFieldId: string;
  onMove: (record: RecordData, toValue: string) => void;
  onOpenRecord?: (r: RecordData) => void;
  onAddInColumn?: (stageValue: string) => void;
}) {
  const [dragId, setDragId] = useState<string | null>(null);
  const [overStage, setOverStage] = useState<string | null>(null);
  const stages = groupField.options ?? [];
  // The group field is the column's own identity; it does not
  // repeat inside the card.
  const shownCardFields = cardFields.filter((f) => f.id !== groupField.id);

  const totalFor = (recordsIn: RecordData[]) => {
    const money = cardFields.find((f) => f.type === "Currency");
    if (!money) return null;
    let micros = 0;
    let seen = false;
    for (const r of recordsIn) {
      const v = r.values[money.id];
      if (v && typeof v === "object") {
        const o = v as { micros?: number };
        if (typeof o.micros === "number") {
          micros += o.micros;
          seen = true;
        }
      }
    }
    return seen ? formatCurrency({ micros, code: "USD" }) : null;
  };

  return (
    <div className="cmp-board">
      {stages.map((stage) => {
        const inStage = records.filter(
          (r) => String(r.values[groupField.id] ?? "") === stage.value,
        );
        const total = totalFor(inStage);
        return (
          <div
            key={stage.value}
            className={`cmp-board-col${overStage === stage.value ? " cmp-board-col-over" : ""}`}
            onDragOver={(e) => {
              e.preventDefault();
              setOverStage(stage.value);
            }}
            onDragLeave={() => setOverStage((s) => (s === stage.value ? null : s))}
            onDrop={(e) => {
              e.preventDefault();
              const rec = records.find((r) => r.id === dragId);
              setOverStage(null);
              setDragId(null);
              if (rec) onMove(rec, stage.value);
            }}
          >
            <div className="cmp-board-col-head">
              <StagePill label={stage.label} stage={stage.stage ?? 3} />
              <span className="cmp-board-col-count">{inStage.length}</span>
              {total && <span className="cmp-board-col-total">{total}</span>}
            </div>
            <div className="cmp-board-col-body">
              {inStage.map((r) => (
                <BoardCard
                  key={r.id}
                  record={r}
                  fields={shownCardFields}
                  titleFieldId={titleFieldId}
                  draggable
                  onDragStart={(rec) => setDragId(rec.id)}
                  onOpen={onOpenRecord}
                />
              ))}
              {inStage.length === 0 && (
                <p className="cmp-board-col-empty">No records</p>
              )}
            </div>
            {onAddInColumn && (
              <CreateAffordance
                variant="row"
                label="New"
                onCreate={() => onAddInColumn(stage.value)}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}

/* ------------------------------------------ record header */
/* Card 24 — logo/initial tile + record name; quick-action
   chips; the "Last interacted" meta line, derived from the
   record's interaction history, never a stored field.
   Settled attribution (which agent or person last touched
   the record, and in which session) renders in the same meta
   line — the design brief places attribution here; the live
   witness layer is a later stage and is not built here. */

export interface Attribution {
  actorName: string;
  actorKind: "person" | "agent";
  detail?: string;
}

export function RecordHeader({
  name,
  logoSrc,
  meta,
  attribution,
  quickActions,
}: {
  name: string;
  logoSrc?: string;
  meta?: string;
  attribution?: Attribution;
  quickActions?: { label: string; icon?: IconName; onClick?: () => void }[];
}) {
  return (
    <div className="cmp-record-header">
      <div className="cmp-record-title-row">
        {logoSrc ? (
          <img className="cmp-record-logo" src={logoSrc} alt="" />
        ) : (
          <span className={`cmp-record-tile cmp-hue-${hueIndex(name)}`}>
            {initialsOf(name).slice(0, 1)}
          </span>
        )}
        <h2 className="cmp-record-name">{name}</h2>
      </div>
      {(meta || attribution) && (
        <p className="cmp-record-meta">
          {meta}
          {attribution && (
            <span className="cmp-record-attribution">
              {meta ? " · " : ""}Last touched by{" "}
              <Avatar
                name={attribution.actorName}
                size="inline"
                kind={attribution.actorKind === "agent" ? "logo" : "initial"}
              />{" "}
              {attribution.actorName}
              {attribution.detail ? ` — ${attribution.detail}` : ""}
            </span>
          )}
        </p>
      )}
      {quickActions && quickActions.length > 0 && (
        <div className="cmp-record-actions">
          {quickActions.map((a) => (
            <button
              key={a.label}
              type="button"
              className="cmp-quick-chip"
              onClick={a.onClick}
            >
              {a.icon && <Icon name={a.icon} size={13} />}
              {a.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/* -------------------------------------- field group section */
/* Card 25 — a collapsible group under a chevron heading.
   Groups, membership and order come from the object's
   metadata; collapsing is a view preference, not a data
   change. The collapsed state is implied by the chevron in
   the reference but not separately evidenced — provisional. */

export function FieldGroupSection({
  title,
  children,
  defaultOpen = true,
}: {
  title: string;
  children: ReactNode;
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <section className="cmp-field-group">
      <button
        type="button"
        className="cmp-field-group-head"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
      >
        <Icon name={open ? "chevron-down" : "chevron-right"} size={13} />
        {title}
      </button>
      {open && <div className="cmp-field-group-body">{children}</div>}
    </section>
  );
}

/* ---------------------------------------------- field row */
/* Card 26 — one field inside a group: icon + label at left;
   value at right — chip for links/domains, pill for selects,
   plain text otherwise, grey placeholder when empty. Fields
   hidden from the actor's role do not render at all (the
   caller filters; this row never masks). Edit-in-place is
   required by the record-editing contract and unevidenced in
   the captures — provisional. */

const FIELD_ICONS: Partial<Record<FieldTypeName, IconName>> = {
  Text: "type",
  Number: "hash",
  Date: "calendar",
  DateTime: "clock",
  Select: "chevron-down",
  MultiSelect: "chevron-down",
  Currency: "card",
  Links: "globe",
  Emails: "mail",
  Phones: "phone",
  Actor: "user",
  Relation: "link",
  MorphRelation: "link",
  RichText: "document",
  Boolean: "check",
  Rating: "star",
  Files: "folder",
};

export function FieldRow({
  field,
  value,
  editable,
  onCommit,
  onOpenRecord,
}: {
  field: FieldDef;
  value: unknown;
  editable?: boolean;
  onCommit?: (v: unknown) => void;
  onOpenRecord?: (id: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const empty = isEmptyValue(value);
  return (
    <div className="cmp-field-row">
      <span className="cmp-field-row-label">
        <Icon name={FIELD_ICONS[field.type] ?? "document"} size={13} />
        {field.label}
      </span>
      <span
        className={`cmp-field-row-value${editable ? " cmp-field-row-editable" : ""}`}
        onClick={
          editable && !editing
            ? () => setEditing(true)
            : undefined
        }
        title={editable ? "Click to edit" : undefined}
      >
        {editing && onCommit ? (
          <FieldEditor
            field={field}
            value={value}
            autoFocus
            onCommit={(v) => {
              setEditing(false);
              onCommit(v);
            }}
          />
        ) : empty ? (
          <span className="cmp-field-placeholder">Empty</span>
        ) : (
          <FieldValue field={field} value={value} onOpenRecord={onOpenRecord} />
        )}
      </span>
    </div>
  );
}

/* ----------------------------------------- relation section */
/* Card 27 — relations are always bidirectional: a link stored
   once is viewed from both ends. The section lists the
   records related through this relation definition,
   permission-filtered by the caller: chips for records the
   actor cannot see are simply not passed in. */

export function RelationSection({
  title,
  records,
  onOpenRecord,
  onAdd,
}: {
  title: string;
  records: LinkedRecord[];
  onOpenRecord?: (id: string) => void;
  onAdd?: () => void;
}) {
  return (
    <section className="cmp-relation">
      <div className="cmp-relation-head">
        <span className="cmp-relation-title">{title}</span>
        <span className="cmp-relation-tools">
          {onAdd && (
            <button
              type="button"
              className="cmp-relation-tool"
              aria-label={`Add to ${title}`}
              onClick={onAdd}
            >
              <Icon name="plus" size={13} />
            </button>
          )}
          <button
            type="button"
            className="cmp-relation-tool"
            aria-label={`Open ${title} in full`}
          >
            <Icon name="export" size={13} />
          </button>
        </span>
      </div>
      {records.length > 0 ? (
        <div className="cmp-relation-chips">
          {records.map((r) => (
            <RecordChip
              key={r.id}
              name={r.name}
              onClick={onOpenRecord ? () => onOpenRecord(r.id) : undefined}
            />
          ))}
        </div>
      ) : (
        <InlineEmptyText>No {title.toLowerCase()} linked yet</InlineEmptyText>
      )}
    </section>
  );
}

/* --------------------------------- record icon action cluster */
/* Card 29 — comment, favourite, previous/next record within
   the current filtered list (position matches the breadcrumb
   counter, computed after permission filtering), kebab. The
   favourite's filled state and the disabled-at-list-ends
   state are unevidenced — token/spec-defined, flagged. */

export function RecordIconCluster({
  favourite,
  onToggleFavourite,
  onComment,
  commentCount,
  onPrev,
  onNext,
  hasPrev,
  hasNext,
  kebabMenu,
}: {
  favourite?: boolean;
  onToggleFavourite?: () => void;
  onComment?: () => void;
  commentCount?: number;
  onPrev?: () => void;
  onNext?: () => void;
  hasPrev?: boolean;
  hasNext?: boolean;
  kebabMenu?: ReactNode;
}) {
  return (
    <span className="cmp-icon-cluster">
      <button
        type="button"
        className="cmp-icon-btn"
        aria-label="Comments"
        onClick={onComment}
      >
        <Icon name="chat" size={15} />
        {commentCount != null && commentCount > 0 && (
          <span className="cmp-icon-count">{commentCount}</span>
        )}
      </button>
      <button
        type="button"
        className={`cmp-icon-btn${favourite ? " cmp-icon-btn-active" : ""}`}
        aria-label={favourite ? "Remove from favourites" : "Add to favourites"}
        aria-pressed={favourite}
        onClick={onToggleFavourite}
      >
        <Icon name={favourite ? "heart-filled" : "heart"} size={15} />
      </button>
      <button
        type="button"
        className="cmp-icon-btn"
        aria-label="Previous record"
        disabled={!hasPrev}
        onClick={onPrev}
      >
        <Icon name="chevron-left" size={15} />
      </button>
      <button
        type="button"
        className="cmp-icon-btn"
        aria-label="Next record"
        disabled={!hasNext}
        onClick={onNext}
      >
        <Icon name="chevron-right" size={15} />
      </button>
      <KebabButton menu={kebabMenu} />
    </span>
  );
}

/* ------------------------------------- record page layout */
/* Card 23 — two-part page generated from the object's
   metadata: left column = header, field groups, relation
   sections; right = the record tab bar over tabbed content;
   the icon action cluster sits at top-right. */

export function RecordPageLayout({
  header,
  left,
  tabs,
  activeTab,
  onTabSelect,
  tabContent,
  actions,
}: {
  header: ReactNode;
  left: ReactNode;
  tabs: RecordTab[];
  activeTab: string;
  onTabSelect: (id: string) => void;
  tabContent: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="cmp-record-page">
      <div className="cmp-record-main">
        {header}
        <div className="cmp-record-fields">{left}</div>
      </div>
      <div className="cmp-record-side">
        <div className="cmp-record-side-head">
          <RecordTabBar tabs={tabs} activeId={activeTab} onSelect={onTabSelect} />
          {actions}
        </div>
        <div className="cmp-record-tab-body">{tabContent}</div>
      </div>
    </div>
  );
}

/* ---------------------------------------------- slide-over */
/* The shared right-hand slide-over shell behind cards 28
   and 35. Closing returns focus to the list with scroll
   position intact — the panel is an overlay, the list never
   unmounts beneath it. */

export function SlideOver({
  open,
  title,
  icon,
  onClose,
  children,
  footer,
  wide,
}: {
  open: boolean;
  title: string;
  icon?: IconName;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  wide?: boolean;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div
      className="cmp-slideover-scrim"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className={`cmp-slideover${wide ? " cmp-slideover-wide" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div className="cmp-slideover-head">
          <span className="cmp-slideover-title">
            {icon && <Icon name={icon} size={15} />}
            {title}
          </span>
          <button
            type="button"
            className="cmp-icon-btn"
            aria-label="Close panel"
            onClick={onClose}
          >
            <Icon name="x" size={15} />
          </button>
        </div>
        <div className="cmp-slideover-body">{children}</div>
        {footer && <div className="cmp-slideover-foot">{footer}</div>}
      </div>
    </div>
  );
}

/* Card 28 — the record side panel: the record page's content
   compressed into the slide-over. Its dark form is
   token-derived and unevidenced — provisional. */
export function RecordSidePanel({
  open,
  title,
  onClose,
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <SlideOver open={open} title={title} onClose={onClose} wide>
      {children}
    </SlideOver>
  );
}

/* --------------------------------- create record side panel */
/* Card 35 — the field form generated from the object's Field
   Definitions, one form per object with no per-object code;
   submit pinned at the bottom with its Ctrl+Enter annotation.
   On success the caller swaps the panel's content to the
   created record (card 28's behaviour). Its dark form and
   validation-error state are unevidenced — the error
   treatment is the product's inline form error, flagged. */

export function CreateRecordPanel({
  open,
  objectName,
  icon,
  fields,
  initialValues,
  onClose,
  onSubmit,
  error,
}: {
  open: boolean;
  objectName: string;
  icon?: IconName;
  fields: FieldDef[];
  initialValues?: Record<string, unknown>;
  onClose: () => void;
  onSubmit: (values: Record<string, unknown>) => void;
  error?: string | null;
}) {
  const [values, setValues] = useState<Record<string, unknown>>(
    initialValues ?? {},
  );
  useEffect(() => {
    if (open) setValues(initialValues ?? {});
  }, [open, initialValues]);

  const set = (id: string, v: unknown) =>
    setValues((prev) => ({ ...prev, [id]: v }));

  return (
    <SlideOver
      open={open}
      title={`New ${objectName}`}
      icon={icon}
      onClose={onClose}
      footer={
        <>
          <span className="cmp-create-hint">
            <kbd>Ctrl</kbd> <kbd>↵</kbd> to create
          </span>
          <PrimaryButton icon="plus" onClick={() => onSubmit(values)}>
            Create
          </PrimaryButton>
        </>
      }
    >
      <form
        className="cmp-create-form"
        onSubmit={(e) => {
          e.preventDefault();
          onSubmit(values);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            onSubmit(values);
          }
        }}
      >
        {error && <p className="cmp-form-error">{error}</p>}
        {fields.map((f) => (
          <div className="cmp-create-field" key={f.id}>
            <CreateFieldControl
              field={f}
              value={values[f.id]}
              onChange={(v) => set(f.id, v)}
            />
          </div>
        ))}
        {/* Enter inside the form submits through the form's own
            handler; the pinned button below is the visible
            affordance and carries the shortcut annotation. */}
        <button type="submit" className="cmp-visually-hidden" tabIndex={-1}>
          Create
        </button>
      </form>
    </SlideOver>
  );
}

function CreateFieldControl({
  field,
  value,
  onChange,
}: {
  field: FieldDef;
  value: unknown;
  onChange: (v: unknown) => void;
}) {
  switch (field.type) {
    case "Select":
      return (
        <SelectField
          label={field.label}
          value={typeof value === "string" ? value : null}
          options={field.options ?? []}
          onChange={onChange}
          variant="panel"
        />
      );
    case "Boolean":
      return (
        <label className="cmp-create-check">
          <input
            type="checkbox"
            checked={Boolean(value)}
            onChange={(e) => onChange(e.target.checked)}
          />
          {field.label}
        </label>
      );
    case "Number":
    case "BigNumber":
      return (
        <TextInput
          label={field.label}
          type="number"
          value={value === null || value === undefined ? "" : String(value)}
          onChange={(s) => onChange(s === "" ? null : Number(s))}
        />
      );
    case "Date":
      return (
        <TextInput
          label={field.label}
          type="date"
          value={typeof value === "string" ? value : ""}
          onChange={(s) => onChange(s || null)}
        />
      );
    case "Currency":
      return (
        <TextInput
          label={field.label}
          type="number"
          value={
            value && typeof value === "object"
              ? String(
                  ((value as { micros?: number }).micros ?? 0) / 1_000_000,
                )
              : ""
          }
          onChange={(s) =>
            onChange(
              s === ""
                ? null
                : { micros: Math.round(Number(s) * 1_000_000), code: "USD" },
            )
          }
        />
      );
    case "Emails":
    case "Phones":
    case "Array":
      return (
        <TextInput
          label={field.label}
          value={asStringList(value).join(", ")}
          onChange={(s) =>
            onChange(
              s.trim() === ""
                ? null
                : s
                    .split(",")
                    .map((x) => x.trim())
                    .filter(Boolean),
            )
          }
        />
      );
    case "Links":
      return (
        <TextInput
          label={field.label}
          value={
            value && typeof value === "object"
              ? String(
                  (value as { domain?: string; url?: string }).domain ??
                    (value as { url?: string }).url ??
                    "",
                )
              : typeof value === "string"
                ? value
                : ""
          }
          placeholder="example.com"
          onChange={(s) => onChange(s.trim() === "" ? null : { domain: s.trim() })}
        />
      );
    case "Relation":
    case "MorphRelation":
      return (
        <TextInput
          label={field.label}
          value={asLinkedRecords(value)
            .map((r) => r.name)
            .join(", ")}
          onChange={() => undefined}
          placeholder="Chosen on the record"
        />
      );
    default:
      return (
        <TextInput
          label={field.label}
          value={value === null || value === undefined ? "" : String(value)}
          onChange={(s) => onChange(s || null)}
        />
      );
  }
}

/* ----------------------------------------------- composer */
/* Card 32 — the unified input: one component across chat,
   comments, discussion and agent sessions. "@" opens mention
   insertion; "/" opens the skills/commands popover. Send is
   disabled (grey) until there is text. The agent variant
   carries the model picker slot (card 57, a later stage). */

export interface ComposerPerson {
  id: string;
  name: string;
}

export function Composer({
  variant = "channel",
  placeholder,
  people,
  commands,
  agentExtras,
  onSend,
}: {
  variant?: "channel" | "comment" | "discussion" | "agent";
  placeholder?: string;
  people?: ComposerPerson[];
  commands?: { id: string; label: string }[];
  agentExtras?: ReactNode;
  onSend: (text: string) => void;
}) {
  const [text, setText] = useState("");
  const [popover, setPopover] = useState<"mention" | "command" | null>(null);
  const [query, setQuery] = useState("");
  const areaRef = useRef<HTMLTextAreaElement>(null);

  const defaultPlaceholder =
    variant === "discussion"
      ? "Add to the discussion… @ mention, / skills"
      : variant === "comment"
        ? "Write a comment… @ mention, / skills"
        : "Message… @ mention, / skills";

  const detectPopover = (value: string) => {
    const upto = value.slice(0, areaRef.current?.selectionStart ?? value.length);
    const m = upto.match(/(^|\s)([@/])([\w-]*)$/);
    if (m) {
      setPopover(m[2] === "@" ? "mention" : "command");
      setQuery(m[3] ?? "");
    } else {
      setPopover(null);
      setQuery("");
    }
  };

  const insertToken = (token: string) => {
    const el = areaRef.current;
    const upto = text.slice(0, el?.selectionStart ?? text.length);
    const rest = text.slice(el?.selectionStart ?? text.length);
    const replaced = upto.replace(/(^|\s)([@/])([\w-]*)$/, `$1${token} `);
    const next = replaced + rest;
    setText(next);
    setPopover(null);
    requestAnimationFrame(() => el?.focus());
  };

  const mentionMatches = (people ?? []).filter((p) =>
    p.name.toLowerCase().includes(query.toLowerCase()),
  );
  const commandMatches = (commands ?? []).filter((c) =>
    c.label.toLowerCase().includes(query.toLowerCase()),
  );

  const send = () => {
    const trimmed = text.trim();
    if (!trimmed) return;
    onSend(trimmed);
    setText("");
    setPopover(null);
  };

  return (
    <div className={`cmp-composer cmp-composer-${variant}`}>
      {popover === "mention" && (
        <div className="cmp-composer-pop" role="listbox" aria-label="Mention">
          {mentionMatches.map((p) => (
            <button
              key={p.id}
              type="button"
              className="cmp-composer-pop-row"
              onClick={() => insertToken(`@${p.name}`)}
            >
              <Avatar name={p.name} size="inline" />
              {p.name}
            </button>
          ))}
          {mentionMatches.length === 0 && (
            <span className="cmp-composer-pop-empty">No people match</span>
          )}
        </div>
      )}
      {popover === "command" && (
        <div className="cmp-composer-pop" role="listbox" aria-label="Commands">
          {commandMatches.map((c) => (
            <button
              key={c.id}
              type="button"
              className="cmp-composer-pop-row"
              onClick={() => insertToken(`/${c.label}`)}
            >
              <Icon name="spark" size={13} />
              {c.label}
            </button>
          ))}
          {commandMatches.length === 0 && (
            <span className="cmp-composer-pop-empty">No skills match</span>
          )}
        </div>
      )}
      <div className="cmp-composer-box">
        <button
          type="button"
          className="cmp-composer-tool"
          aria-label="Attach"
        >
          <Icon name="plus" size={16} />
        </button>
        <textarea
          ref={areaRef}
          className="cmp-composer-input"
          rows={1}
          value={text}
          placeholder={placeholder ?? defaultPlaceholder}
          aria-label={placeholder ?? defaultPlaceholder}
          onChange={(e) => {
            setText(e.target.value);
            detectPopover(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
            if (e.key === "Escape") setPopover(null);
          }}
        />
        {agentExtras}
        <button type="button" className="cmp-composer-tool" aria-label="Dictate">
          <Icon name="mic" size={16} />
        </button>
        <button
          type="button"
          className={`cmp-composer-send${text.trim() ? " cmp-composer-send-ready" : ""}`}
          aria-label="Send"
          disabled={!text.trim()}
          onClick={send}
        >
          <Icon name="send" size={15} />
        </button>
      </div>
    </div>
  );
}

/* --------------------------------------------- rich text */
/* Card 34 — the Rich Text type's editor and rendered body.
   Documents are operation-based with append-only history in
   this product's build; the editor therefore works in blocks
   and hands the caller a serialised body on every change —
   the operations are derived from block edits by the caller.
   Mentions inside the body are Links. */

function renderInline(text: string): ReactNode[] {
  const parts: ReactNode[] = [];
  const re = /(\*\*[^*]+\*\*|\*[^*]+\*|\[[^\]]+\]\([^)]+\)|@[\w][\w ]*?)(?=\s|$|[.,;:!?])/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let k = 0;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) parts.push(text.slice(last, m.index));
    const tok = m[0];
    if (tok.startsWith("**")) {
      parts.push(<strong key={k++}>{tok.slice(2, -2)}</strong>);
    } else if (tok.startsWith("*")) {
      parts.push(<em key={k++}>{tok.slice(1, -1)}</em>);
    } else if (tok.startsWith("[")) {
      const inner = tok.match(/\[([^\]]+)\]\(([^)]+)\)/);
      if (inner) {
        parts.push(
          <a key={k++} href={inner[2]} onClick={(e) => e.preventDefault()}>
            {inner[1]}
          </a>,
        );
      } else parts.push(tok);
    } else if (tok.startsWith("@")) {
      parts.push(
        <span key={k++} className="cmp-mention">
          {tok}
        </span>,
      );
    }
    last = m.index + tok.length;
  }
  if (last < text.length) parts.push(text.slice(last));
  return parts;
}

export function RichTextBody({ text }: { text: string }) {
  const lines = text.split("\n");
  const blocks: ReactNode[] = [];
  let bullets: string[] = [];
  const flush = (key: string) => {
    if (bullets.length > 0) {
      const items = bullets;
      blocks.push(
        <ul key={key}>
          {items.map((b, i) => (
            <li key={i}>{renderInline(b)}</li>
          ))}
        </ul>,
      );
      bullets = [];
    }
  };
  lines.forEach((line, i) => {
    if (line.startsWith("- ")) {
      bullets.push(line.slice(2));
      return;
    }
    flush(`ul-${i}`);
    if (line.startsWith("## ")) {
      blocks.push(<h3 key={i}>{renderInline(line.slice(3))}</h3>);
    } else if (line.startsWith("# ")) {
      blocks.push(<h2 key={i}>{renderInline(line.slice(2))}</h2>);
    } else if (line.trim() === "") {
      blocks.push(<p key={i} className="cmp-richtext-gap" />);
    } else {
      blocks.push(<p key={i}>{renderInline(line)}</p>);
    }
  });
  flush("ul-end");
  return <div className="cmp-richtext-body">{blocks}</div>;
}

export function RichTextEditor({
  value,
  onChange,
  placeholder = "Type '/' for commands, '@' for mentions",
}: {
  value: string;
  onChange: (text: string) => void;
  placeholder?: string;
}) {
  const [blocks, setBlocks] = useState<string[]>(() =>
    value ? value.split("\n") : [""],
  );
  const [slashFor, setSlashFor] = useState<number | null>(null);
  const [dragIdx, setDragIdx] = useState<number | null>(null);

  const commit = (next: string[]) => {
    setBlocks(next);
    onChange(next.join("\n"));
  };

  const applySlash = (idx: number, kind: "h1" | "h2" | "bullet" | "text") => {
    const prefix =
      kind === "h1" ? "# " : kind === "h2" ? "## " : kind === "bullet" ? "- " : "";
    const next = [...blocks];
    next[idx] = prefix + next[idx].replace(/^\s*\/\S*\s?/, "");
    setSlashFor(null);
    commit(next);
  };

  return (
    <div className="cmp-richtext-editor">
      {blocks.map((block, i) => (
        <div
          className="cmp-richtext-block"
          key={i}
          draggable
          onDragStart={() => setDragIdx(i)}
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => {
            e.preventDefault();
            if (dragIdx === null || dragIdx === i) return;
            const next = [...blocks];
            const [moved] = next.splice(dragIdx, 1);
            next.splice(i, 0, moved ?? "");
            setDragIdx(null);
            commit(next);
          }}
        >
          <span className="cmp-richtext-handle" aria-hidden="true">
            <Icon name="dots-vertical" size={12} />
          </span>
          <input
            className="cmp-richtext-line"
            value={block}
            placeholder={i === 0 && blocks.length === 1 ? placeholder : ""}
            aria-label={`Block ${i + 1}`}
            onChange={(e) => {
              const next = [...blocks];
              next[i] = e.target.value;
              setSlashFor(e.target.value.trimStart().startsWith("/") ? i : null);
              commit(next);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                const next = [...blocks];
                next.splice(i + 1, 0, "");
                commit(next);
                requestAnimationFrame(() => {
                  const inputs = document.querySelectorAll<HTMLInputElement>(
                    ".cmp-richtext-line",
                  );
                  inputs[i + 1]?.focus();
                });
              }
              if (e.key === "Backspace" && block === "" && blocks.length > 1) {
                e.preventDefault();
                commit(blocks.filter((_, j) => j !== i));
              }
            }}
          />
          {slashFor === i && (
            <span className="cmp-richtext-slash">
              <button type="button" onClick={() => applySlash(i, "h1")}>
                Heading 1
              </button>
              <button type="button" onClick={() => applySlash(i, "h2")}>
                Heading 2
              </button>
              <button type="button" onClick={() => applySlash(i, "bullet")}>
                Bulleted list
              </button>
              <button type="button" onClick={() => applySlash(i, "text")}>
                Text
              </button>
            </span>
          )}
        </div>
      ))}
    </div>
  );
}

/* ---------------------------------------------- CRM sidebar */
/* Card 36 — the pane sidebar specialised for CRM: Records,
   Sales, Pipelines, and the footer actions. Import opens the
   import flow; Export is the one crossing act and is
   admin-gated by its own surface. Pipelines listed are those
   the actor can see (the caller filters). */

export interface CrmPipelineRef {
  id: string;
  name: string;
}

export function CrmSidebar({
  companyCount,
  peopleCount,
  pipelines,
  activeId,
  onSelect,
}: {
  companyCount?: number;
  peopleCount?: number;
  pipelines: CrmPipelineRef[];
  activeId?: string;
  onSelect?: (id: string) => void;
}) {
  const groups: SidebarGroup[] = [
    {
      title: "Records",
      items: [
        { id: "companies", label: "Companies", icon: "building", badge: companyCount, badgeTone: "count" as const },
        { id: "people", label: "People", icon: "user", badge: peopleCount, badgeTone: "count" as const },
      ],
    },
    {
      title: "Sales",
      items: [
        { id: "tasks", label: "Tasks", icon: "tasks" },
        { id: "email", label: "Email", icon: "mail" },
        { id: "notes", label: "Notes", icon: "document" },
        { id: "calls", label: "Calls", icon: "phone" },
      ],
    },
    {
      title: "Pipelines",
      items: [
        ...pipelines.map((p) => ({
          id: `pipeline:${p.id}`,
          label: p.name,
          icon: "card" as IconName,
        })),
        { id: "new-pipeline", label: "New pipeline", icon: "plus" as IconName },
      ],
    },
  ];
  return (
    <div className="cmp-pane-sidebar cmp-crm-sidebar">
      <SidebarGroups groups={groups} activeId={activeId} onSelect={onSelect} />
      <div className="cmp-crm-foot">
        <button type="button" onClick={() => onSelect?.("import")}>
          <Icon name="import" size={14} />
          Import
        </button>
        <button type="button" onClick={() => onSelect?.("export")}>
          <Icon name="export" size={14} />
          Export
        </button>
        <button type="button" onClick={() => onSelect?.("crm-settings")}>
          <Icon name="sliders" size={14} />
          CRM settings
        </button>
      </div>
    </div>
  );
}

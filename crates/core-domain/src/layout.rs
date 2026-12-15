//! WP8 (domain half) — Layout storage (specification pass S26,
//! plan decision D9).
//!
//! Layout is shell-owned state: the arrangement of panes,
//! surfaces, and focus a member sees. The core stores it without
//! interpreting it beyond the shell contract's structural rules,
//! keyed by (member, workspace, device class), so layout syncs
//! within a device class and never across classes. The first-ever
//! run opens the Unified Inbox as the single pane.
//!
//! Recorded shell limits (the pass leaves them unknown; the
//! brief directs recorded values): at most six panes — opening a
//! seventh focuses the existing pane for the item or replaces
//! the least-recently-used pane, decided shell-side with the
//! member told, never a silent refusal; a layout document is at
//! most 256 KiB serialised.

use crate::coll;
use crate::{ActorContext, Domain, DomainError, DomainResult};
use intendant_core_store::Store;

/// The maximum number of panes in one layout (recorded value).
pub const MAX_PANES: usize = 6;
/// The maximum serialised size of a layout document, in bytes
/// (recorded value).
pub const MAX_LAYOUT_BYTES: usize = 262_144;

/// The device classes layout is keyed by. Desktop and web are one
/// class: the same shell codebase serves both.
pub const DEVICE_DESKTOP: &str = "desktop";
pub const DEVICE_MOBILE: &str = "mobile";

fn layout_key(ctx: &ActorContext, device_class: &str) -> String {
    format!(
        "{}:{}:{}",
        ctx.user_id.to_hex(),
        ctx.workspace_id.to_hex(),
        device_class
    )
}

/// The first-run layout: the live floor (Home) as the single
/// pane — the app opens on the work, per the witness-layer
/// brief. Saved layouts are unaffected and restore as saved.
pub fn first_run_layout() -> serde_json::Value {
    serde_json::json!({
        "panes": [ { "surface": "home" } ],
        "focused": 0,
    })
}

/// Validate a layout document against the shell contract's
/// structural rules. Returns the pane count on success.
pub fn validate_layout(document: &serde_json::Value) -> DomainResult<usize> {
    let serialised = document.to_string();
    if serialised.len() > MAX_LAYOUT_BYTES {
        return Err(DomainError::Unprocessable(format!(
            "layout document exceeds {MAX_LAYOUT_BYTES} bytes"
        )));
    }
    let object = document
        .as_object()
        .ok_or_else(|| DomainError::validation("layout must be an object"))?;
    let panes = object
        .get("panes")
        .and_then(|p| p.as_array())
        .ok_or_else(|| DomainError::validation("layout needs a panes array"))?;
    if panes.is_empty() || panes.len() > MAX_PANES {
        return Err(DomainError::Unprocessable(format!(
            "a layout holds between one and {MAX_PANES} panes"
        )));
    }
    for pane in panes {
        let surface = pane
            .get("surface")
            .and_then(|s| s.as_str())
            .ok_or_else(|| DomainError::validation("every pane names a surface"))?;
        if surface.is_empty() {
            return Err(DomainError::validation("every pane names a surface"));
        }
    }
    if let Some(focused) = object.get("focused") {
        let focused = focused
            .as_u64()
            .ok_or_else(|| DomainError::validation("focused must be a pane index"))?;
        if (focused as usize) >= panes.len() {
            return Err(DomainError::validation(
                "focused must index an existing pane",
            ));
        }
    }
    Ok(panes.len())
}

impl<S: Store> Domain<S> {
    fn check_device_class(device_class: &str) -> DomainResult<()> {
        match device_class {
            DEVICE_DESKTOP | DEVICE_MOBILE => Ok(()),
            _ => Err(DomainError::validation("unknown device class")),
        }
    }

    /// The member's layout for one device class in the current
    /// workspace. A member with no stored layout gets the
    /// first-run layout (the Unified Inbox as the single pane);
    /// nothing is stored until the shell saves a change.
    pub fn get_layout(
        &self,
        ctx: &ActorContext,
        device_class: &str,
    ) -> DomainResult<crate::Layout> {
        Self::check_device_class(device_class)?;
        let stored: Option<crate::Layout> =
            self.load(coll::LAYOUTS, &layout_key(ctx, device_class))?;
        Ok(stored.unwrap_or(crate::Layout {
            member_id: ctx.user_id,
            workspace_id: ctx.workspace_id,
            device_class: device_class.to_string(),
            document: first_run_layout(),
            updated_at: self.now(),
        }))
    }

    /// Persist a layout change. Changes persist immediately (the
    /// shell may debounce its calls, at most). One item, one pane
    /// is a shell-side rule enforced here structurally: two panes
    /// naming the same item are refused, so the shell focuses the
    /// existing pane instead, per the pass.
    pub fn save_layout(
        &self,
        ctx: &ActorContext,
        device_class: &str,
        document: serde_json::Value,
    ) -> DomainResult<crate::Layout> {
        let _guard = self.write_guard();
        Self::check_device_class(device_class)?;
        validate_layout(&document)?;
        if let Some(panes) = document.get("panes").and_then(|p| p.as_array()) {
            let mut seen_items = std::collections::BTreeSet::new();
            for pane in panes {
                if let Some(item) = pane.get("item_id").and_then(|i| i.as_str()) {
                    if !seen_items.insert(item.to_string()) {
                        return Err(DomainError::Unprocessable(
                            "one item occupies at most one pane".to_string(),
                        ));
                    }
                }
            }
        }
        let layout = crate::Layout {
            member_id: ctx.user_id,
            workspace_id: ctx.workspace_id,
            device_class: device_class.to_string(),
            document,
            updated_at: self.now(),
        };
        self.save(coll::LAYOUTS, &layout_key(ctx, device_class), &layout)?;
        Ok(layout)
    }

    /// Total sign-out effect for layout: the member's stored
    /// layouts in this workspace are removed for every device
    /// class, so the next person on a device starts from the
    /// first-run layout with none of the previous account's
    /// arrangement. (Per-device caches are shell-side and cleared
    /// by the shell's own sign-out path.)
    pub fn clear_layouts(&self, ctx: &ActorContext) -> DomainResult<()> {
        let _guard = self.write_guard();
        for class in [DEVICE_DESKTOP, DEVICE_MOBILE] {
            self.delete_record(coll::LAYOUTS, &layout_key(ctx, class))?;
        }
        Ok(())
    }
}

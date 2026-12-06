//! WP10 step 0 — the shared rich-text substrate (M2 constraint 8).
//!
//! One block-document model serves S11, S12, and S13. A body is a
//! list of blocks (paragraphs, headings, bullet lists, checklists);
//! each block carries inline runs with marks and references
//! (mentions of members and Items, links, file references). Every
//! body has a plain-text projection used by search, export, and
//! notifications. The substrate holds no permission truth: a
//! mention is content, and what it grants or notifies is decided
//! by the owning surface at the S03/S05 boundary.

use crate::foundation::Id;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MentionKind {
    Member,
    Item,
    Space,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inline {
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub code: bool,
    /// An external or in-system link target (opaque address text).
    #[serde(default)]
    pub link: Option<String>,
    /// A mention reference: the kind and identifier of the target.
    /// The display label is resolved at read time from the target
    /// (the M1 current-label rule), never stored as truth here.
    #[serde(default)]
    pub mention_kind: Option<MentionKind>,
    #[serde(default)]
    pub mention_id: Option<Id>,
    /// A reference to a File Item carried as body content.
    #[serde(default)]
    pub file_ref: Option<Id>,
}

impl Inline {
    pub fn plain(text: impl Into<String>) -> Inline {
        Inline {
            text: text.into(),
            bold: false,
            italic: false,
            code: false,
            link: None,
            mention_kind: None,
            mention_id: None,
            file_ref: None,
        }
    }
    pub fn mention_member(user_id: Id, label: impl Into<String>) -> Inline {
        Inline {
            mention_kind: Some(MentionKind::Member),
            mention_id: Some(user_id),
            ..Inline::plain(label)
        }
    }
    pub fn mention_item(item_id: Id, label: impl Into<String>) -> Inline {
        Inline {
            mention_kind: Some(MentionKind::Item),
            mention_id: Some(item_id),
            ..Inline::plain(label)
        }
    }
}

/// The kind of target an Embedded View block renders. Database
/// kinds are carried by the substrate from WP11 on; their data
/// surface activates with the database package (WP13).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EmbeddedTargetKind {
    SavedView,
    TaskView,
    Database,
    DatabaseView,
    Item,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Paragraph {
        inlines: Vec<Inline>,
    },
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    BulletList {
        items: Vec<Vec<Inline>>,
    },
    Checklist {
        items: Vec<ChecklistItem>,
    },
    /// An Embedded View: a live rendering of a target's current
    /// data at read time, under the reader's standing. The block
    /// stores only the reference, never a copy of the data.
    EmbeddedView {
        kind: EmbeddedTargetKind,
        target_id: Id,
        #[serde(default)]
        label: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChecklistItem {
    pub checked: bool,
    pub inlines: Vec<Inline>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RichText {
    pub blocks: Vec<Block>,
}

fn inlines_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        out.push_str(&inline.text);
    }
    out
}

impl RichText {
    pub fn from_plain(text: &str) -> RichText {
        if text.trim().is_empty() {
            return RichText { blocks: Vec::new() };
        }
        RichText {
            blocks: text
                .split('\n')
                .map(|line| Block::Paragraph {
                    inlines: vec![Inline::plain(line)],
                })
                .collect(),
        }
    }

    pub fn paragraph(text: impl Into<String>) -> RichText {
        RichText {
            blocks: vec![Block::Paragraph {
                inlines: vec![Inline::plain(text)],
            }],
        }
    }

    /// The plain-text projection: search, export, and notifications
    /// read this, never the block structure.
    pub fn plain_text(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        for block in &self.blocks {
            match block {
                Block::Paragraph { inlines } | Block::Heading { inlines, .. } => {
                    lines.push(inlines_text(inlines))
                }
                Block::BulletList { items } => {
                    for item in items {
                        lines.push(format!("- {}", inlines_text(item)));
                    }
                }
                Block::Checklist { items } => {
                    for item in items {
                        let mark = if item.checked { "x" } else { " " };
                        lines.push(format!("[{mark}] {}", inlines_text(&item.inlines)));
                    }
                }
                Block::EmbeddedView { label, .. } => {
                    lines.push(format!("[embedded: {label}]"));
                }
            }
        }
        lines.join("\n")
    }

    pub fn is_empty(&self) -> bool {
        self.plain_text().trim().is_empty()
    }

    /// Every member mention in the body, in document order,
    /// deduplicated.
    pub fn member_mentions(&self) -> Vec<Id> {
        let mut out: Vec<Id> = Vec::new();
        let mut visit = |inlines: &[Inline]| {
            for inline in inlines {
                if inline.mention_kind == Some(MentionKind::Member) {
                    if let Some(id) = inline.mention_id {
                        if !out.contains(&id) {
                            out.push(id);
                        }
                    }
                }
            }
        };
        for block in &self.blocks {
            match block {
                Block::Paragraph { inlines } | Block::Heading { inlines, .. } => visit(inlines),
                Block::BulletList { items } => {
                    for item in items {
                        visit(item);
                    }
                }
                Block::Checklist { items } => {
                    for item in items {
                        visit(&item.inlines);
                    }
                }
                Block::EmbeddedView { .. } => {}
            }
        }
        out
    }

    /// Every Item mention in the body, in document order,
    /// deduplicated.
    pub fn item_mentions(&self) -> Vec<Id> {
        let mut out: Vec<Id> = Vec::new();
        for block in &self.blocks {
            let visit = |inlines: &[Inline], out: &mut Vec<Id>| {
                for inline in inlines {
                    if inline.mention_kind == Some(MentionKind::Item) {
                        if let Some(id) = inline.mention_id {
                            if !out.contains(&id) {
                                out.push(id);
                            }
                        }
                    }
                }
            };
            match block {
                Block::Paragraph { inlines } | Block::Heading { inlines, .. } => {
                    visit(inlines, &mut out)
                }
                Block::BulletList { items } => {
                    for item in items {
                        visit(item, &mut out);
                    }
                }
                Block::Checklist { items } => {
                    for item in items {
                        visit(&item.inlines, &mut out);
                    }
                }
                Block::EmbeddedView { .. } => {}
            }
        }
        out
    }

    /// Every Embedded View reference in the body, in document
    /// order: (target kind, target identifier).
    pub fn embedded_refs(&self) -> Vec<(EmbeddedTargetKind, Id)> {
        let mut out = Vec::new();
        for block in &self.blocks {
            if let Block::EmbeddedView {
                kind, target_id, ..
            } = block
            {
                out.push((*kind, *target_id));
            }
        }
        out
    }

    /// Checklist item texts in document order (the bulk-creation
    /// source for S12 Section 4.2).
    pub fn checklist_texts(&self) -> Vec<String> {
        let mut out = Vec::new();
        for block in &self.blocks {
            if let Block::Checklist { items } = block {
                for item in items {
                    out.push(inlines_text(&item.inlines));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_projection_covers_blocks_and_checklists() {
        let body = RichText {
            blocks: vec![
                Block::Heading {
                    level: 1,
                    inlines: vec![Inline::plain("Title")],
                },
                Block::Checklist {
                    items: vec![
                        ChecklistItem {
                            checked: true,
                            inlines: vec![Inline::plain("done")],
                        },
                        ChecklistItem {
                            checked: false,
                            inlines: vec![Inline::plain("todo")],
                        },
                    ],
                },
            ],
        };
        assert_eq!(body.plain_text(), "Title\n[x] done\n[ ] todo");
        assert_eq!(body.checklist_texts(), vec!["done", "todo"]);
    }

    #[test]
    fn whitespace_only_body_is_empty() {
        assert!(RichText::from_plain("   ").is_empty());
    }
}

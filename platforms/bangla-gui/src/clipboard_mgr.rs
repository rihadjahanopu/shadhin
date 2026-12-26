//! Opt-in local RAM-only clipboard snippet history with pinning (Gboard-inspired).
//!
//! Never syncs to cloud and clears unpinned entries automatically on app exit to keep
//! copied text private and offline.

use std::collections::VecDeque;

pub const MAX_CLIPBOARD_ITEMS: usize = 20;
const MAX_CLIPBOARD_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardEntry {
    pub text: String,
    pub pinned: bool,
}

#[derive(Debug, Default, Clone)]
pub struct ClipboardHistory {
    items: VecDeque<ClipboardEntry>,
}

impl ClipboardHistory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a copied text snippet if non-empty, bounded, and not already at the top.
    pub fn record(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.len() > MAX_CLIPBOARD_BYTES {
            return false;
        }
        if self.items.front().is_some_and(|e| e.text == trimmed) {
            return false;
        }
        // Keep pinned status if re-copied.
        let was_pinned = if let Some(pos) = self.items.iter().position(|e| e.text == trimmed) {
            self.items.remove(pos).is_some_and(|e| e.pinned)
        } else {
            false
        };
        self.items.push_front(ClipboardEntry {
            text: trimmed.to_owned(),
            pinned: was_pinned,
        });
        // Evict oldest unpinned entries beyond MAX_CLIPBOARD_ITEMS.
        while self.items.len() > MAX_CLIPBOARD_ITEMS {
            if let Some(pos) = self.items.iter().rposition(|e| !e.pinned) {
                self.items.remove(pos);
            } else {
                break;
            }
        }
        true
    }

    pub fn toggle_pin(&mut self, index: usize) {
        if let Some(entry) = self.items.get_mut(index) {
            entry.pinned = !entry.pinned;
        }
    }

    pub fn clear_unpinned(&mut self) {
        self.items.retain(|e| e.pinned);
    }

    pub fn entries(&self) -> Vec<&ClipboardEntry> {
        let mut pinned: Vec<&ClipboardEntry> = self.items.iter().filter(|e| e.pinned).collect();
        let mut rest: Vec<&ClipboardEntry> = self.items.iter().filter(|e| !e.pinned).collect();
        pinned.append(&mut rest);
        pinned
    }
}

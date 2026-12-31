//! Composable pane-tree layout model for built-in and user-defined layouts.
//!
//! Both built-in layouts (`classic`, rebuilt with bordered panes, and `panes`)
//! and user-defined custom layouts share the same tree representation so panes
//! can be reordered, swapped, toggled, and resized uniformly.
use anyhow::{bail, Result};
use ratatui::layout::{Constraint, Layout, Rect};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_DEPTH: usize = 6;

/// A single UI pane that can be placed anywhere in a layout tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneKind {
    /// Full bordered player with cover art, audio quality, spectrum, and seek bar.
    PlayerBig,
    /// Compact 6-row play bar.
    PlayerCompact,
    /// Speaker / player selector list.
    Players,
    /// Active playback queue.
    Queue,
    /// Main content browser (Music, Search, Details, or Controls menu).
    Browser,
    /// Library navigation sidebar.
    Library,
}

impl PaneKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlayerBig => "Big player",
            Self::PlayerCompact => "Compact player",
            Self::Players => "Players",
            Self::Queue => "Queue",
            Self::Browser => "Browser",
            Self::Library => "Library",
        }
    }
}

/// Direction a container splits its area along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// Recursive tree of bordered panes and weighted splits.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum LayoutNode {
    Pane {
        pane: PaneKind,
    },
    Split {
        axis: Axis,
        ratios: Vec<u16>,
        children: Vec<LayoutNode>,
    },
}

impl LayoutNode {
    /// The default layout: reinvented `classic` arranged with bordered panes.
    /// Big player on top; Players + Queue stacked on the left (35%); Browser on the right (65%).
    pub fn classic() -> Self {
        Self::Split {
            axis: Axis::Vertical,
            ratios: vec![25, 75],
            children: vec![
                Self::Pane {
                    pane: PaneKind::PlayerBig,
                },
                Self::Split {
                    axis: Axis::Horizontal,
                    ratios: vec![35, 65],
                    children: vec![
                        Self::Split {
                            axis: Axis::Vertical,
                            ratios: vec![40, 60],
                            children: vec![
                                Self::Pane {
                                    pane: PaneKind::Players,
                                },
                                Self::Pane {
                                    pane: PaneKind::Queue,
                                },
                            ],
                        },
                        Self::Pane {
                            pane: PaneKind::Browser,
                        },
                    ],
                },
            ],
        }
    }

    /// The built-in `panes` preset: Library + Players sidebar, Browser main area,
    /// and compact play bar at the bottom.
    pub fn panes_preset() -> Self {
        Self::Split {
            axis: Axis::Vertical,
            ratios: vec![80, 20],
            children: vec![
                Self::Split {
                    axis: Axis::Horizontal,
                    ratios: vec![22, 78],
                    children: vec![
                        Self::Split {
                            axis: Axis::Vertical,
                            ratios: vec![65, 35],
                            children: vec![
                                Self::Pane {
                                    pane: PaneKind::Library,
                                },
                                Self::Pane {
                                    pane: PaneKind::Players,
                                },
                            ],
                        },
                        Self::Pane {
                            pane: PaneKind::Browser,
                        },
                    ],
                },
                Self::Pane {
                    pane: PaneKind::PlayerCompact,
                },
            ],
        }
    }

    /// Verify that the layout tree is well-formed, bounded in depth, has no
    /// duplicate panes, and keeps a Browser pane reachable.
    pub fn validate(&self) -> Result<()> {
        let mut seen = HashSet::new();
        self.check(0, &mut seen)?;
        if !seen.contains(&PaneKind::Browser) {
            bail!("custom_layout must include a browser pane");
        }
        Ok(())
    }

    fn check(&self, depth: usize, seen: &mut HashSet<PaneKind>) -> Result<()> {
        if depth > MAX_DEPTH {
            bail!("custom_layout nesting exceeds {MAX_DEPTH} levels");
        }
        match self {
            Self::Pane { pane } => {
                if !seen.insert(*pane) {
                    bail!("custom_layout contains duplicate pane `{}`", pane.label());
                }
                Ok(())
            }
            Self::Split {
                ratios, children, ..
            } => {
                if children.is_empty() {
                    bail!("custom_layout split must have at least one child");
                }
                if ratios.len() != children.len() {
                    bail!("custom_layout split ratios must match the number of children");
                }
                if ratios.contains(&0) {
                    bail!("custom_layout split ratios must be greater than zero");
                }
                for child in children {
                    child.check(depth + 1, seen)?;
                }
                Ok(())
            }
        }
    }

    /// Every pane in tree traversal order.
    pub fn panes(&self) -> Vec<PaneKind> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut Vec<PaneKind>) {
        match self {
            Self::Pane { pane } => out.push(*pane),
            Self::Split { children, .. } => {
                for child in children {
                    child.collect(out);
                }
            }
        }
    }

    /// Swap two panes' positions anywhere in the tree. Returns whether both existed.
    pub fn swap(&mut self, a: PaneKind, b: PaneKind) -> bool {
        if a == b {
            return false;
        }
        let all = self.panes();
        if !all.contains(&a) || !all.contains(&b) {
            return false;
        }
        self.replace_pair(a, b);
        true
    }

    fn replace_pair(&mut self, a: PaneKind, b: PaneKind) {
        match self {
            Self::Pane { pane } if *pane == a => *pane = b,
            Self::Pane { pane } if *pane == b => *pane = a,
            Self::Pane { .. } => {}
            Self::Split { children, .. } => {
                for child in children {
                    child.replace_pair(a, b);
                }
            }
        }
    }

    /// Move `pane` earlier (`delta < 0`) or later (`delta > 0`) in pane order by
    /// swapping with its neighbor.
    pub fn move_pane(&mut self, pane: PaneKind, delta: isize) -> bool {
        let all = self.panes();
        let Some(pos) = all.iter().position(|p| *p == pane) else {
            return false;
        };
        let target = pos.saturating_add_signed(delta).min(all.len() - 1);
        if target == pos {
            return false;
        }
        self.swap(pane, all[target])
    }

    /// Flip `PlayerBig` <-> `PlayerCompact` in place.
    pub fn toggle_player_size(&mut self) -> bool {
        match self {
            Self::Pane { pane } if *pane == PaneKind::PlayerBig => {
                *pane = PaneKind::PlayerCompact;
                true
            }
            Self::Pane { pane } if *pane == PaneKind::PlayerCompact => {
                *pane = PaneKind::PlayerBig;
                true
            }
            Self::Pane { .. } => false,
            Self::Split { children, .. } => children.iter_mut().any(Self::toggle_player_size),
        }
    }

    /// Toggle an optional pane on or off. Never removes `Browser`.
    pub fn toggle_pane(&mut self, pane: PaneKind) -> bool {
        if pane == PaneKind::Browser {
            return false;
        }
        if self.panes().contains(&pane) {
            return self.remove_pane(pane);
        }
        match self {
            Self::Split {
                ratios, children, ..
            } => {
                ratios.push(30);
                children.push(Self::Pane { pane });
                true
            }
            Self::Pane { pane: current } => {
                let existing = *current;
                *self = Self::Split {
                    axis: Axis::Horizontal,
                    ratios: vec![70, 30],
                    children: vec![Self::Pane { pane: existing }, Self::Pane { pane }],
                };
                true
            }
        }
    }

    fn remove_pane(&mut self, target: PaneKind) -> bool {
        let Self::Split {
            ratios, children, ..
        } = self
        else {
            return false;
        };
        if let Some(idx) = children
            .iter()
            .position(|child| matches!(child, Self::Pane { pane } if *pane == target))
        {
            children.remove(idx);
            if idx < ratios.len() {
                ratios.remove(idx);
            }
            if children.len() == 1 {
                *self = children.remove(0);
            }
            return true;
        }
        for child in children.iter_mut() {
            if child.remove_pane(target) {
                return true;
            }
        }
        false
    }

    /// Flip `Horizontal` <-> `Vertical` on the split directly containing `pane`.
    pub fn toggle_axis(&mut self, pane: PaneKind) -> bool {
        let Self::Split { axis, children, .. } = self else {
            return false;
        };
        if children
            .iter()
            .any(|child| matches!(child, Self::Pane { pane: p } if *p == pane))
        {
            *axis = match *axis {
                Axis::Horizontal => Axis::Vertical,
                Axis::Vertical => Axis::Horizontal,
            };
            return true;
        }
        children.iter_mut().any(|child| child.toggle_axis(pane))
    }

    /// Adjust the ratio of the direct child containing `pane`, clamped to `10..=90`.
    pub fn adjust_ratio(&mut self, pane: PaneKind, delta: i16) -> bool {
        let Self::Split {
            ratios, children, ..
        } = self
        else {
            return false;
        };
        for child in children.iter_mut() {
            if child.adjust_ratio(pane, delta) {
                return true;
            }
        }
        if children.len() < 2 {
            return false;
        }
        let Some(idx) = children
            .iter()
            .position(|child| matches!(child, Self::Pane { pane: p } if *p == pane))
        else {
            return false;
        };
        let next = ratios[idx].saturating_add_signed(delta).clamp(10, 90);
        if next == ratios[idx] {
            return false;
        }
        ratios[idx] = next;
        true
    }

    /// Resolve every pane in the tree into concrete `Rect`s inside `area`.
    /// `fixed` may supply an exact length for a direct child pane along a split
    /// (for example, exact height of `PlayerBig` or `PlayerCompact` in a vertical split).
    pub fn resolve<F>(&self, area: Rect, fixed: &F) -> Vec<(PaneKind, Rect)>
    where
        F: Fn(PaneKind, Axis, Rect) -> Option<u16>,
    {
        let mut out = Vec::new();
        self.resolve_into(area, fixed, &mut out);
        out
    }

    fn resolve_into<F>(&self, area: Rect, fixed: &F, out: &mut Vec<(PaneKind, Rect)>)
    where
        F: Fn(PaneKind, Axis, Rect) -> Option<u16>,
    {
        if area.width == 0 || area.height == 0 {
            return;
        }
        match self {
            Self::Pane { pane } => out.push((*pane, area)),
            Self::Split {
                axis,
                ratios,
                children,
            } => {
                if children.is_empty() {
                    return;
                }
                let constraints: Vec<Constraint> = children
                    .iter()
                    .enumerate()
                    .map(|(index, child)| {
                        if let Self::Pane { pane } = child {
                            if let Some(len) = fixed(*pane, *axis, area) {
                                return Constraint::Length(len);
                            }
                        }
                        let weight = ratios.get(index).copied().unwrap_or(1).max(1);
                        Constraint::Fill(weight)
                    })
                    .collect();
                let layout = match axis {
                    Axis::Horizontal => Layout::horizontal(constraints),
                    Axis::Vertical => Layout::vertical(constraints),
                };
                for (child, rect) in children.iter().zip(layout.split(area).iter()) {
                    child.resolve_into(*rect, fixed, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_presets_validate_and_resolve_non_empty_rects() {
        for preset in [LayoutNode::classic(), LayoutNode::panes_preset()] {
            preset.validate().unwrap();
            let resolved = preset.resolve(Rect::new(0, 0, 120, 36), &|pane, axis, _| match (
                pane, axis,
            ) {
                (PaneKind::PlayerBig, Axis::Vertical) => Some(7),
                (PaneKind::PlayerCompact, Axis::Vertical) => Some(6),
                _ => None,
            });
            assert_eq!(resolved.len(), preset.panes().len());
            assert!(resolved.iter().all(|(_, r)| r.width > 0 && r.height > 0));
        }
    }

    #[test]
    fn swap_move_toggle_and_ratio_adjustments_work() {
        let mut tree = LayoutNode::classic();
        assert_eq!(
            tree.panes(),
            [
                PaneKind::PlayerBig,
                PaneKind::Players,
                PaneKind::Queue,
                PaneKind::Browser
            ]
        );
        assert!(tree.swap(PaneKind::Players, PaneKind::Queue));
        assert_eq!(
            tree.panes(),
            [
                PaneKind::PlayerBig,
                PaneKind::Queue,
                PaneKind::Players,
                PaneKind::Browser
            ]
        );
        assert!(tree.move_pane(PaneKind::Queue, -1));
        assert_eq!(tree.panes()[0], PaneKind::Queue);
        assert!(tree.toggle_player_size());
        assert!(tree.panes().contains(&PaneKind::PlayerCompact));
        assert!(tree.adjust_ratio(PaneKind::Browser, 5));
        assert!(tree.toggle_axis(PaneKind::Queue));
        assert!(!tree.toggle_pane(PaneKind::Browser));
        assert!(tree.toggle_pane(PaneKind::Queue));
        assert!(!tree.panes().contains(&PaneKind::Queue));
        assert!(tree.toggle_pane(PaneKind::Queue));
        assert!(tree.panes().contains(&PaneKind::Queue));
        tree.validate().unwrap();
    }

    #[test]
    fn validation_rejects_missing_browser_duplicates_and_zero_ratios() {
        let no_browser = LayoutNode::Pane {
            pane: PaneKind::Queue,
        };
        assert!(no_browser.validate().is_err());

        let dup = LayoutNode::Split {
            axis: Axis::Horizontal,
            ratios: vec![50, 50],
            children: vec![
                LayoutNode::Pane {
                    pane: PaneKind::Browser,
                },
                LayoutNode::Pane {
                    pane: PaneKind::Browser,
                },
            ],
        };
        assert!(dup.validate().is_err());

        let zero = LayoutNode::Split {
            axis: Axis::Horizontal,
            ratios: vec![0, 100],
            children: vec![
                LayoutNode::Pane {
                    pane: PaneKind::Players,
                },
                LayoutNode::Pane {
                    pane: PaneKind::Browser,
                },
            ],
        };
        assert!(zero.validate().is_err());
    }
}

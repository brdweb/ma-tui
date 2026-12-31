//! Interactive in-app layout editor for moving, resizing, toggling, and saving
//! custom pane layouts with live preview.
use crate::{
    config::Layout,
    layout::{LayoutNode, PaneKind},
    theme::Palette,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

pub enum LayoutEdit {
    Continue,
    Save(LayoutNode),
    Cancel,
}

pub struct LayoutEditor {
    pub tree: LayoutNode,
    pub selected: PaneKind,
    previous_layout: Layout,
    previous_custom: Option<LayoutNode>,
}

impl LayoutEditor {
    pub fn open(current_layout: Layout, current_custom: Option<LayoutNode>) -> Self {
        let tree = current_custom.clone().unwrap_or_else(|| {
            if current_layout == Layout::Panes {
                LayoutNode::panes_preset()
            } else {
                LayoutNode::classic()
            }
        });
        let selected = tree.panes().first().copied().unwrap_or(PaneKind::Browser);
        Self {
            tree,
            selected,
            previous_layout: current_layout,
            previous_custom: current_custom,
        }
    }

    pub fn restore(&self) -> (Layout, Option<LayoutNode>) {
        (self.previous_layout, self.previous_custom.clone())
    }

    fn step_selection(&mut self, forward: bool) {
        let panes = self.tree.panes();
        if panes.is_empty() {
            return;
        }
        let at = panes.iter().position(|p| *p == self.selected).unwrap_or(0);
        let next = if forward {
            (at + 1) % panes.len()
        } else {
            (at + panes.len() - 1) % panes.len()
        };
        self.selected = panes[next];
    }

    fn ensure_selected(&mut self) {
        let panes = self.tree.panes();
        if !panes.contains(&self.selected) {
            self.selected = panes.first().copied().unwrap_or(PaneKind::Browser);
        }
    }

    pub fn key(&mut self, key: KeyEvent) -> LayoutEdit {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => return LayoutEdit::Cancel,
            KeyCode::Enter => return LayoutEdit::Save(self.tree.clone()),
            KeyCode::Char('s') if ctrl => return LayoutEdit::Save(self.tree.clone()),
            KeyCode::Tab | KeyCode::Down | KeyCode::Right | KeyCode::Char('j') => {
                self.step_selection(true);
            }
            KeyCode::BackTab | KeyCode::Up | KeyCode::Left | KeyCode::Char('k') => {
                self.step_selection(false);
            }
            KeyCode::Char(']' | '>' | 'J') => {
                self.tree.move_pane(self.selected, 1);
            }
            KeyCode::Char('[' | '<' | 'K') => {
                self.tree.move_pane(self.selected, -1);
            }
            KeyCode::Char('+' | '=') => {
                self.tree.adjust_ratio(self.selected, 5);
            }
            KeyCode::Char('-' | '_') => {
                self.tree.adjust_ratio(self.selected, -5);
            }
            KeyCode::Char('v') => {
                self.tree.toggle_axis(self.selected);
            }
            KeyCode::Char('p') => {
                let was_big = self.selected == PaneKind::PlayerBig;
                let was_compact = self.selected == PaneKind::PlayerCompact;
                if self.tree.toggle_player_size() {
                    if was_big {
                        self.selected = PaneKind::PlayerCompact;
                    } else if was_compact {
                        self.selected = PaneKind::PlayerBig;
                    }
                }
            }
            KeyCode::Char('1') => {
                let panes = self.tree.panes();
                if panes.contains(&PaneKind::PlayerBig) {
                    self.tree.toggle_pane(PaneKind::PlayerBig);
                } else if panes.contains(&PaneKind::PlayerCompact) {
                    self.tree.toggle_pane(PaneKind::PlayerCompact);
                } else {
                    self.tree.toggle_pane(PaneKind::PlayerBig);
                }
                self.ensure_selected();
            }
            KeyCode::Char('2') => {
                self.tree.toggle_pane(PaneKind::Players);
                self.ensure_selected();
            }
            KeyCode::Char('3') => {
                self.tree.toggle_pane(PaneKind::Queue);
                self.ensure_selected();
            }
            KeyCode::Char('4') => {
                self.tree.toggle_pane(PaneKind::Library);
                self.ensure_selected();
            }
            KeyCode::Char('r') => {
                self.tree = LayoutNode::classic();
                self.ensure_selected();
            }
            KeyCode::Char('R') => {
                self.tree = LayoutNode::panes_preset();
                self.ensure_selected();
            }
            _ => {}
        }
        LayoutEdit::Continue
    }

    pub fn draw_bar(&self, frame: &mut Frame, area: Rect, palette: Palette) {
        if area.height == 0 {
            return;
        }
        let dim = Style::default().fg(palette.secondary);
        let mut row0 = vec![
            Span::styled(" LAYOUT EDITOR ", palette.filled()),
            Span::raw("  "),
        ];
        for (index, pane) in self.tree.panes().into_iter().enumerate() {
            if index > 0 {
                row0.push(Span::styled(" · ", dim));
            }
            if pane == self.selected {
                row0.push(Span::styled(
                    format!("[{}]", pane.label()),
                    Style::default().fg(palette.accent),
                ));
            } else {
                row0.push(Span::styled(pane.label(), dim));
            }
        }
        frame.render_widget(Paragraph::new(Line::from(row0)), Rect { height: 1, ..area });
        if area.height > 1 {
            let hints = "Tab select · [/] move · +/- size · v flip split · p big/compact · 1-4 toggle · r/R presets · Enter save · Esc cancel";
            frame.render_widget(
                Paragraph::new(hints).style(dim),
                Rect {
                    y: area.y + 1,
                    height: 1,
                    ..area
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(editor: &mut LayoutEditor, code: KeyCode) -> LayoutEdit {
        editor.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn editor_moves_toggles_flips_and_saves_custom_layout() {
        let mut editor = LayoutEditor::open(Layout::Classic, None);
        assert_eq!(editor.selected, PaneKind::PlayerBig);
        press(&mut editor, KeyCode::Char('p'));
        assert_eq!(editor.selected, PaneKind::PlayerCompact);
        press(&mut editor, KeyCode::Tab);
        assert_eq!(editor.selected, PaneKind::Players);
        press(&mut editor, KeyCode::Char(']'));
        assert_eq!(
            editor.tree.panes(),
            [
                PaneKind::PlayerCompact,
                PaneKind::Queue,
                PaneKind::Players,
                PaneKind::Browser
            ]
        );
        press(&mut editor, KeyCode::Char('4'));
        assert!(editor.tree.panes().contains(&PaneKind::Library));
        press(&mut editor, KeyCode::Char('v'));
        let LayoutEdit::Save(saved) = press(&mut editor, KeyCode::Enter) else {
            panic!("expected Save");
        };
        saved.validate().unwrap();
    }
}

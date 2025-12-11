use async_trait::async_trait;
use crossterm::event::{Event, KeyCode};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    prelude::Frame,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Borders, Clear, Paragraph, Widget},
};

use crate::state::Focus;

use super::{Modal, ModalAction, ModalStateAccess};

/// Modal for choosing between creating a snapshot or backup
#[derive(Debug)]
pub(crate) struct BackupChoiceModal {
    instance_name: String,
    property_domain: String,
    selected: usize, // 0 = Snapshot, 1 = Backup
}

impl BackupChoiceModal {
    pub(crate) fn new(instance_name: String, property_domain: String) -> Self {
        Self {
            instance_name,
            property_domain,
            selected: 0,
        }
    }
}

#[async_trait]
impl Modal for BackupChoiceModal {
    async fn handle_event(
        &mut self,
        event: &Event,
        _state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        let Event::Key(key) = event else {
            return Ok(ModalAction::None);
        };

        match key.code {
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => {
                return Ok(ModalAction::Close);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = 1;
            }
            KeyCode::Char('s' | 'S') => {
                // Shortcut for Snapshot - create confirmation modal
                return Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                    super::ActionConfirmation::create_snapshot_single_instance(
                        &self.instance_name,
                        &self.property_domain,
                    ),
                ))));
            }
            KeyCode::Char('b' | 'B') => {
                // Shortcut for Backup
                return Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                    super::BackupManualModal::new(
                        self.instance_name.clone(),
                        &vestacp_lite_lib::models::Settings::default(),
                    ),
                ))));
            }
            KeyCode::Enter => {
                return match self.selected {
                    0 => {
                        // Snapshot - create confirmation modal
                        Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                            super::ActionConfirmation::create_snapshot_single_instance(
                                &self.instance_name,
                                &self.property_domain,
                            ),
                        ))))
                    }
                    1 => {
                        // Backup
                        Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                            super::BackupManualModal::new(
                                self.instance_name.clone(),
                                &vestacp_lite_lib::models::Settings::default(),
                            ),
                        ))))
                    }
                    _ => Ok(ModalAction::None),
                };
            }
            _ => {}
        }

        Ok(ModalAction::None)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());
        let buf = f.buffer_mut();

        Clear.render(area, buf);

        let block = Block::default()
            .title(format!(" Snapshot or Backup: {} ", self.instance_name))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));

        let inner = block.inner(area);
        block.render(area, buf);

        // Layout: Description + 2 buttons + Help
        let chunks = Layout::vertical([
            Constraint::Length(2), // Description
            Constraint::Length(1), // Spacing
            Constraint::Length(3), // Snapshot button
            Constraint::Length(3), // Backup button
            Constraint::Length(1), // Spacing
            Constraint::Length(2), // Help
        ])
        .split(inner);

        // Description
        let description = Paragraph::new(vec![
            Line::from("Choose the operation type:").style(Style::default().fg(Color::Gray)),
        ]);
        description.render(chunks[0], buf);

        // Snapshot button
        let snapshot_style = if self.selected == 0 {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };

        let snapshot_block =
            Block::default()
                .borders(Borders::ALL)
                .border_style(if self.selected == 0 {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default().fg(Color::DarkGray)
                });

        let snapshot_inner = snapshot_block.inner(chunks[2]);
        snapshot_block.render(chunks[2], buf);

        let snapshot_text =
            Paragraph::new(Line::from("[S] Snapshot (Incus)").style(snapshot_style)).centered();
        snapshot_text.render(snapshot_inner, buf);

        // Backup button
        let backup_style = if self.selected == 1 {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::White)
        };

        let backup_block =
            Block::default()
                .borders(Borders::ALL)
                .border_style(if self.selected == 1 {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default().fg(Color::DarkGray)
                });

        let backup_inner = backup_block.inner(chunks[3]);
        backup_block.render(chunks[3], buf);

        let backup_text =
            Paragraph::new(Line::from("[B] Backup (Export to S3)").style(backup_style)).centered();
        backup_text.render(backup_inner, buf);

        // Help text
        let help = Paragraph::new(vec![
            Line::from("↑/↓: Select • Enter: Confirm • Esc: Cancel")
                .style(Style::default().fg(Color::DarkGray)),
        ])
        .centered();
        help.render(chunks[5], buf);
    }

    fn popup_area(&self, area: Rect) -> Rect {
        // Center a 60x14 modal
        let width = 60.min(area.width);
        let height = 14.min(area.height);
        Rect {
            x: area.x + (area.width.saturating_sub(width)) / 2,
            y: area.y + (area.height.saturating_sub(height)) / 2,
            width,
            height,
        }
    }
}

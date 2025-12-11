use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Flex, Layout};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph};

use vestacp_lite_lib::models::AutoUpdateSetting;
use vestacp_lite_lib::self_update::CustomRelease;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

#[derive(Debug)]
pub(crate) struct UpdateAvailable {
    release: CustomRelease,
    selected_button: usize,
    is_updating: bool,
}

impl UpdateAvailable {
    pub(crate) fn new(release: CustomRelease) -> Self {
        Self {
            release,
            selected_button: 0,
            is_updating: false,
        }
    }

    fn button_labels() -> [&'static str; 4] {
        ["Always", "Yes (once)", "No (once)", "Never"]
    }

    #[allow(clippy::unnecessary_wraps)]
    fn handle_button_action(
        &mut self,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        match self.selected_button {
            0 => {
                // Always - update setting and trigger update
                state.settings.autoupdate = AutoUpdateSetting::Always;
                let props = state.properties.properties().cloned().collect::<Vec<_>>();
                let settings = state.settings.clone();
                state.background_task_tracker.spawn(async move {
                    if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await {
                        tracing::error!("Failed to save settings after autoupdate change: {}", e);
                    }
                });
                Ok(self.trigger_update(state))
            }
            1 => {
                // Yes (once) - don't change setting, just trigger update
                Ok(self.trigger_update(state))
            }
            2 => {
                // No (once) - just close
                Ok(ModalAction::Close)
            }
            3 => {
                // Never - update setting and close
                state.settings.autoupdate = AutoUpdateSetting::Never;
                let props = state.properties.properties().cloned().collect::<Vec<_>>();
                let settings = state.settings.clone();
                state.background_task_tracker.spawn(async move {
                    if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await {
                        tracing::error!("Failed to save settings after autoupdate change: {}", e);
                    }
                });
                Ok(ModalAction::Close)
            }
            _ => Ok(ModalAction::None),
        }
    }

    fn trigger_update(&mut self, _state: &mut ModalStateAccess) -> ModalAction {
        self.is_updating = true;
        // Return action to signal the app should exit and apply update
        ModalAction::ApplyUpdate(self.release.clone())
    }
}

#[async_trait]
impl Modal for UpdateAvailable {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        // Don't allow interaction while updating
        if self.is_updating {
            return Ok(ModalAction::None);
        }

        if let Event::Key(KeyEvent { code, .. }) = event {
            match code {
                KeyCode::Left | KeyCode::Char('h') => {
                    if self.selected_button > 0 {
                        self.selected_button -= 1;
                    }
                    Ok(ModalAction::None)
                }
                KeyCode::Right | KeyCode::Char('l') => {
                    if self.selected_button < 3 {
                        self.selected_button += 1;
                    }
                    Ok(ModalAction::None)
                }
                KeyCode::Enter => self.handle_button_action(state),
                KeyCode::Esc if !self.is_updating => Ok(ModalAction::Close),
                _ => Ok(ModalAction::None),
            }
        } else {
            Ok(ModalAction::None)
        }
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());

        let title = if self.is_updating {
            " Update Available (Updating...) "
        } else {
            " Update Available "
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(title);

        let inner = modal_block(area, block, f.buffer_mut());

        let chunks = Layout::vertical([
            Constraint::Length(3), // Message
            Constraint::Length(1), // Spacer
            Constraint::Length(1), // Buttons
        ])
        .split(inner);

        // Render message
        let message = if self.is_updating {
            format!(
                "Downloading and installing version {}...\n\nThe application will restart automatically.",
                self.release.version
            )
        } else {
            format!(
                "A new version is available: {}\n\nWould you like to update?",
                self.release.version
            )
        };

        let message_paragraph = Paragraph::new(message)
            .style(Style::default())
            .alignment(Alignment::Center);
        f.render_widget(message_paragraph, chunks[0]);

        // Render buttons (only if not updating)
        if !self.is_updating {
            let button_area = chunks[2];
            let button_labels = Self::button_labels();
            #[allow(clippy::cast_possible_truncation)]
            let button_widths: Vec<u16> = button_labels
                .iter()
                .map(|label| label.len() as u16 + 4)
                .collect();

            let button_constraints: Vec<Constraint> = button_widths
                .iter()
                .map(|&w| Constraint::Length(w))
                .collect();

            let button_layout = Layout::horizontal(button_constraints)
                .flex(Flex::Center)
                .split(button_area);

            for (i, (label, &chunk)) in button_labels.iter().zip(button_layout.iter()).enumerate() {
                let style = if i == self.selected_button {
                    Style::default().fg(Color::Black).bg(Color::Cyan).bold()
                } else {
                    Style::default().fg(Color::White)
                };

                let button_text = format!("[ {label} ]");
                let button = Paragraph::new(button_text)
                    .style(style)
                    .alignment(Alignment::Center);
                f.render_widget(button, chunk);
            }
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        let vertical = Layout::vertical([Constraint::Percentage(40)]).flex(Flex::Center);
        let horizontal = Layout::horizontal([Constraint::Percentage(60)]).flex(Flex::Center);
        let [area] = vertical.areas(area);
        let [area] = horizontal.areas(area);
        area
    }
}

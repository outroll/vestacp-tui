#![allow(clippy::unused_async)]

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Borders, Paragraph};
use tracing::{debug, error, info};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::ui::widgets::modal::Modal;
use crate::ui::widgets::modal::{ModalAction, ModalStateAccess, modal_block};

type ActionFn = Box<
    dyn Fn(&mut ModalStateAccess) -> Result<ModalAction, Box<dyn std::error::Error + Send>> + Send,
>;

pub struct ActionConfirmation {
    pub action_text: String,
    pub confirmation_text: String,
    pub title: String,
    input: Input,
    action: ActionFn,
}

impl std::fmt::Debug for ActionConfirmation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActionConfirmation")
            .field("action_text", &self.action_text)
            .field("confirmation_text", &self.confirmation_text)
            .field("title", &self.title)
            .field("input", &self.input)
            .field("action", &"<closure>")
            .finish()
    }
}

impl ActionConfirmation {
    pub(crate) fn new(
        action_text: impl Into<String>,
        confirmation_text: impl Into<String>,
        title: impl Into<String>,
        action: impl Fn(&mut ModalStateAccess) -> Result<ModalAction, Box<dyn std::error::Error + Send>>
        + Send
        + 'static,
    ) -> Self {
        Self {
            action_text: action_text.into(),
            confirmation_text: confirmation_text.into(),
            title: title.into(),
            input: Input::default(),
            action: Box::new(action),
        }
    }

    pub async fn delete_property(name: impl Into<String>, domain: impl Into<String>) -> Self {
        let domain_str = domain.into();
        Self::new(
            format!("You are about to delete the property '{}'.", name.into()),
            domain_str.clone(),
            "Delete Property",
            move |state| {
                tracing::info!("Delete property action executing");

                // Clone the property before removing it from state
                let property_to_delete = state.properties.selected().cloned();

                if let Some(ref property) = property_to_delete {
                    info!(
                        property_name = %property.name,
                        property_domain = %property.domain,
                        "Removing property from UI state"
                    );
                }

                // Remove the property from UI state BEFORE saving
                state.properties.remove_selected();

                if let Some(property) = property_to_delete {
                    // Spawn async task to delete instances and cleanup
                    state.background_task_tracker.spawn(async move {
                        // Step 1: Delete all instances
                        if let Err(errs) = property.delete_instances().await {
                            for (instance_name, err) in errs {
                                error!("Failed to delete instance '{}': {}", instance_name, err);
                            }
                            // Continue with cleanup even if some instances failed
                        }

                        // Step 2: Remove from Belljar config
                        if let Err(e) = property.remove_from_belljar_config().await {
                            error!("Failed to remove property from Belljar config: {}", e);
                        }

                        info!("Property '{}' deleted successfully", property.domain);
                    });

                    // Save the updated properties list (without the deleted property)
                    let props = state.properties.properties().cloned().collect::<Vec<_>>();
                    let settings = state.settings.clone();
                    state.background_task_tracker.spawn(async move {
                        if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await
                        {
                            error!("Failed to save properties after deletion: {}", e);
                        }
                    });
                }

                Ok(ModalAction::Close)
            },
        )
    }

    pub fn restore_snapshot(
        instance_name: impl Into<String>,
        property_domain: impl AsRef<str>,
        snapshot_name: impl Into<String>,
    ) -> Self {
        let instance_name = instance_name.into();
        let property_domain = property_domain.as_ref();
        let snapshot_name = snapshot_name.into();
        Self::new(
            format!(
                "You are about to restore the snapshot '{snapshot_name}' for instance '{instance_name}' on property '{property_domain}'. This action cannot be undone."
            ),
            instance_name.clone(),
            "Restore Snapshot",
            move |state| {
                if let Some(property) = state.properties.selected_mut()
                    && let Some(instance) =
                        property.instances.iter().find(|i| i.name == instance_name)
                {
                    // Spawn async restore operation without blocking
                    let instance = instance.clone();
                    let snapshot_name = snapshot_name.clone();
                    state.background_task_tracker.spawn(async move {
                        match instance.restore(&snapshot_name).await {
                            Ok(()) => println!("Restore operation started successfully"),
                            Err(e) => eprintln!("Failed to start restore: {e}"),
                        }
                    });
                }
                Ok(ModalAction::Close)
            },
        )
    }

    pub fn create_snapshot_single_instance(
        instance_name: impl Into<String>,
        property_domain: impl Into<String>,
    ) -> Self {
        let instance_name = instance_name.into();
        let property_domain = property_domain.into();
        Self::new(
            format!(
                "You are about to create a manual snapshot for instance '{instance_name}' on property '{property_domain}'."
            ),
            instance_name.clone(),
            "Create Snapshot",
            move |state| {
                if let Some(property) = state.properties.selected_mut()
                    && let Some(instance) =
                        property.instances.iter().find(|i| i.name == instance_name)
                {
                    // Spawn async snapshot operation without blocking
                    let instance = instance.clone();
                    state.background_task_tracker.spawn(async move {
                        match instance.snapshot().await {
                            Ok(_) => println!("Snapshot operation started successfully"),
                            Err(e) => eprintln!("Failed to create snapshot: {e}"),
                        }
                    });
                }
                Ok(ModalAction::Close)
            },
        )
    }

    pub fn create_snapshot_all_instances(property_domain: impl Into<String>) -> Self {
        let property_domain = property_domain.into();
        Self::new(
            format!(
                "You are about to create a manual snapshot for all instances on property '{property_domain}'."
            ),
            property_domain.clone(),
            "Create Snapshots",
            move |state| {
                if let Some(property) = state.properties.selected_mut() {
                    // Spawn async snapshot operation without blocking
                    let property = property.clone();
                    state.background_task_tracker.spawn(async move {
                        match property.snapshot_all_instances().await {
                            Ok(()) => println!("Snapshot operations started successfully"),
                            Err(e) => eprintln!("Failed to start snapshots: {e:?}"),
                        }
                    });
                }
                Ok(ModalAction::Close)
            },
        )
    }

    fn layout(area: Rect) -> [Rect; 4] {
        let [action_area, prompt_area, buttons_area] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .areas(area);

        let [prompt_area, input_area] =
            Layout::horizontal([Constraint::Length(20), Constraint::Fill(1)]).areas(prompt_area);

        [action_area, prompt_area, input_area, buttons_area]
    }
}

impl Widget for &mut ActionConfirmation {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [action_area, prompt_area, input_area, buttons_area] = ActionConfirmation::layout(area);

        Paragraph::new(self.action_text.as_str())
            .centered()
            .render(action_area, buf);

        Paragraph::new(format!("Type '{}' to confirm:", self.confirmation_text))
            .centered()
            .render(prompt_area, buf);

        Paragraph::new(self.input.value())
            .block(Block::new().borders(Borders::BOTTOM).yellow())
            .render(input_area, buf);

        let buttons_area: [_; 2] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
            .flex(Flex::SpaceBetween)
            .areas(buttons_area);

        let buttons = [
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Enter.to_span().gray(),
                "]".to_span().magenta(),
                "Confirm".to_span(),
            ]),
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                "Cancel".to_span(),
            ]),
        ];

        for (button, area) in buttons.iter().zip(buttons_area) {
            button.render(area, buf);
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
#[async_trait]
impl Modal for ActionConfirmation {
    #[tracing::instrument(level = tracing::Level::TRACE)]
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        Ok(match event {
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => {
                debug!(
                    input_value = %self.input.value(),
                    confirmation_text = %self.confirmation_text,
                    matches = %(self.input.value() == self.confirmation_text),
                    "Enter pressed in confirmation modal"
                );
                debug!(input = ?self.input.value(), "Current input value");
                debug!(?self.confirmation_text, "Expected confirmation text");
                if self.input.value() == self.confirmation_text {
                    info!("Confirmation text matches, executing action");
                    (self.action)(state)?
                } else {
                    debug!("Confirmation text does not match, ignoring Enter");
                    ModalAction::None
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => ModalAction::Close,
            event => {
                self.input.handle_event(event);
                ModalAction::None
            }
        })
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title(self.title.as_str()),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());
        if let Some(pos) = self.get_cursor_position(area) {
            f.set_cursor_position(pos);
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        let width = (area.width / 2).max(40).min(area.width.saturating_sub(4));
        let height = 8_u16.min(area.height.saturating_sub(2));
        let x = (area.width.saturating_sub(width)) / 2;
        let y = (area.height.saturating_sub(height)) / 2;

        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn get_cursor_position(&self, area: Rect) -> Option<Position> {
        let [_, _, input_area, _] = Self::layout(area);

        Some(Position {
            x: input_area.x + self.input.cursor() as u16,
            y: input_area.y,
        })
    }
}

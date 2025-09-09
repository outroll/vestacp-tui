use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Borders, HighlightSpacing, List, ListItem, ListState, Paragraph};
use tracing::error;

use crate::models::snapshot::InstanceSnapshot;
use crate::ui::widgets::modal::Modal;
use crate::ui::widgets::modal::{ModalAction, ModalStateAccess, modal_block};

#[derive(Debug)]
pub struct SnapshotSelection {
    /// The instance name for which we're selecting a snapshot
    instance_name: String,
    /// The property domain for display purposes
    property_domain: String,
    /// List of available snapshots
    snapshots: Vec<InstanceSnapshot>,
    /// Current selection in the list
    list_state: ListState,
    /// Whether we're loading snapshots
    loading: bool,
    /// Error message if loading failed
    error: Option<String>,
}

impl SnapshotSelection {
    pub fn new(instance_name: String, property_domain: String) -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0)); // Select first item by default

        Self {
            instance_name,
            property_domain,
            snapshots: Vec::new(),
            list_state,
            loading: true,
            error: None,
        }
    }

    /// Load snapshots for the instance
    pub fn load_snapshots(&mut self) {
        match InstanceSnapshot::list_snapshots(&self.instance_name) {
            Ok(snapshots) => {
                self.snapshots = snapshots;
                self.loading = false;

                // Ensure we have a valid selection
                if !self.snapshots.is_empty() {
                    self.list_state.select(Some(0));
                }
            }
            Err(e) => {
                self.error = Some(format!("Failed to load snapshots: {e}"));
                self.loading = false;
            }
        }
    }

    fn move_up(&mut self) {
        if self.snapshots.is_empty() {
            return;
        }

        let selected = self.list_state.selected().unwrap_or(0);
        let new_index = if selected == 0 {
            self.snapshots.len() - 1
        } else {
            selected - 1
        };
        self.list_state.select(Some(new_index));
    }

    fn move_down(&mut self) {
        if self.snapshots.is_empty() {
            return;
        }

        let selected = self.list_state.selected().unwrap_or(0);
        let new_index = if selected >= self.snapshots.len() - 1 {
            0
        } else {
            selected + 1
        };
        self.list_state.select(Some(new_index));
    }

    fn get_selected_snapshot(&self) -> Option<&InstanceSnapshot> {
        self.list_state
            .selected()
            .and_then(|i| self.snapshots.get(i))
    }

    #[allow(clippy::cast_precision_loss)]
    fn format_size(size: i128) -> String {
        const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
        let mut size = size as f64;
        let mut unit_index = 0;

        while size >= 1024.0 && unit_index < UNITS.len() - 1 {
            size /= 1024.0;
            unit_index += 1;
        }

        if unit_index == 0 {
            format!("{:.0} {}", size, UNITS[unit_index])
        } else {
            format!("{:.1} {}", size, UNITS[unit_index])
        }
    }

    fn layout(area: Rect) -> [Rect; 4] {
        let [title_area, content_area, help_area] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(2),
        ])
        .areas(area);

        let [list_area, info_area] =
            Layout::horizontal([Constraint::Fill(2), Constraint::Fill(1)]).areas(content_area);

        [title_area, list_area, info_area, help_area]
    }
}

impl Widget for &mut SnapshotSelection {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let [title_area, list_area, info_area, help_area] = SnapshotSelection::layout(area);

        // Title
        let title = format!(
            "Select snapshot to restore for '{}' on '{}'",
            self.instance_name, self.property_domain
        );
        Paragraph::new(title)
            .style(Style::default().bold())
            .wrap(ratatui::widgets::Wrap { trim: true })
            .render(title_area, buf);

        if self.loading {
            Paragraph::new("Loading snapshots...")
                .style(Style::default().fg(Color::Yellow))
                .render(list_area, buf);
            return;
        }

        if let Some(error) = &self.error {
            Paragraph::new(error.as_str())
                .style(Style::default().fg(Color::Red))
                .wrap(ratatui::widgets::Wrap { trim: true })
                .render(list_area, buf);
            return;
        }

        if self.snapshots.is_empty() {
            Paragraph::new("No snapshots available for this instance")
                .style(Style::default().fg(Color::Gray))
                .render(list_area, buf);
        } else {
            // Snapshot list
            let items: Vec<ListItem> = self
                .snapshots
                .iter()
                .map(|snapshot| {
                    let size_str = SnapshotSelection::format_size(snapshot.size);
                    let text = format!("{} ({})", snapshot.name, size_str);
                    ListItem::new(text)
                })
                .collect();

            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title("Snapshots"))
                .highlight_style(Style::default().black().on_yellow().bold())
                .highlight_symbol(">")
                .highlight_spacing(HighlightSpacing::Always);

            ratatui::widgets::StatefulWidget::render(list, list_area, buf, &mut self.list_state);

            // Snapshot details
            if let Some(snapshot) = self.get_selected_snapshot() {
                let mut details = vec![
                    format!("Name: {}", snapshot.name),
                    format!("Created: {}", snapshot.created_at),
                    format!("Size: {}", SnapshotSelection::format_size(snapshot.size)),
                ];

                if let Some(expires) = &snapshot.expires_at {
                    details.push(format!("Expires: {expires}"));
                }

                let details_text = details.join("\n");
                Paragraph::new(details_text)
                    .block(Block::default().borders(Borders::ALL).title("Details"))
                    .wrap(ratatui::widgets::Wrap { trim: true })
                    .render(info_area, buf);
            }
        }

        // Help text
        let help_items = if self.snapshots.is_empty() {
            vec![Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                " Cancel".to_span(),
            ])]
        } else {
            vec![Line::from_iter([
                "[".to_span().magenta(),
                "↑↓".to_span().gray(),
                "]".to_span().magenta(),
                " Navigate ".to_span(),
                "[".to_span().magenta(),
                KeyCode::Enter.to_span().gray(),
                "]".to_span().magenta(),
                " Restore ".to_span(),
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                " Cancel".to_span(),
            ])]
        };

        Paragraph::new(help_items).centered().render(help_area, buf);
    }
}

impl Modal for SnapshotSelection {
    fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error>> {
        // If still loading, only allow escape
        if self.loading {
            if let Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) = event
            {
                return Ok(ModalAction::Close);
            }
            return Ok(ModalAction::None);
        }

        // If there's an error or no snapshots, only allow escape
        if self.error.is_some() || self.snapshots.is_empty() {
            if let Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) = event
            {
                return Ok(ModalAction::Close);
            }
            return Ok(ModalAction::None);
        }

        let ret = match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                self.move_up();
                ModalAction::None
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                self.move_down();
                ModalAction::None
            }
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => {
                if let Some(snapshot) = self.get_selected_snapshot() {
                    if let Some(property) = state.properties.selected_mut() {
                        if let Some(instance) = property
                            .instances
                            .iter()
                            .find(|i| i.name == self.instance_name)
                            && let Err(err) = instance.restore(&snapshot.name)
                        {
                            error!(?err, "Failed to start restore");
                            return Err(Box::new(err));
                        }
                    } else {
                        error!("No property selected");
                        return Err(Box::new(std::io::Error::other("No property selected")));
                    }
                }
                ModalAction::Close
            }
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => ModalAction::Close,
            _ => ModalAction::None,
        };
        state.scheduler_client.recheck()?;
        Ok(ret)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        // Load snapshots on first render
        if self.loading && self.error.is_none() {
            self.load_snapshots();
        }

        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title("Restore from Snapshot"),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());
    }

    fn popup_area(&self, area: Rect) -> Rect {
        Rect {
            x: area.width / 8,
            y: area.height / 6,
            width: area.width * 3 / 4,
            height: area.height * 2 / 3,
        }
    }
}

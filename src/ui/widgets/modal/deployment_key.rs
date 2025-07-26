use std::cell::LazyCell;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Paragraph};
use tracing::debug;

use crate::ui::widgets::modal::{ShouldQuit, modal_block};

#[derive(Debug)]
pub struct DeploymentKey {
    property_key: Option<String>,
    generated_key: LazyCell<String>,
}

impl DeploymentKey {
    pub fn new(property_key: Option<impl Into<String>>) -> Self {
        Self {
            property_key: property_key.map(Into::into),
            generated_key: LazyCell::new(Self::generate_deployment_key),
        }
    }

    /// Generates a new deployment key consisting of 64 random alphanumeric characters.
    fn generate_deployment_key() -> String {
        use rand::distr::Alphanumeric;
        use rand::{Rng as _, rng};

        rng()
            .sample_iter(&Alphanumeric)
            .take(64)
            .map(char::from)
            .collect()
    }

    fn key(&self) -> &String {
        self.property_key
            .as_ref()
            .unwrap_or_else(|| &*self.generated_key)
    }

    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) -> (ShouldQuit, Option<String>) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => (true, Some(self.key().clone())),
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => (true, None),
            Event::Key(KeyEvent {
                code: KeyCode::Char('c'),
                modifiers: KeyModifiers::CONTROL,
                ..
            }) => {
                debug!("Clipboard copy functionality yet to be implemented.");
                (false, None)
            }
            _ => (false, None),
        }
    }
}

impl Widget for &mut DeploymentKey {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            Rect {
                x: area.width / 12,
                y: area.height / 3,
                width: area.width * 5 / 6,
                height: 11,
            },
            Block::bordered().title("Deployment key"),
            buf,
        );

        let [info_area, key_area, buttons_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .flex(Flex::Center)
        .areas(area);

        let key_is_new = self.property_key.is_none();

        Paragraph::new(Line::from_iter([
            if key_is_new {
                "Generated."
            } else {
                "Retrieved deployment key."
            }
            .to_span(),
            "Save this key securely.".to_span().yellow().bold(),
        ]))
        .render(info_area, buf);

        let buttons_area: [_; 3] = Layout::horizontal(Constraint::from_fills([1; 3]))
            .flex(Flex::SpaceBetween)
            .areas(buttons_area);

        let buttons = [
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Enter.to_span().gray(),
                "]".to_span().magenta(),
                "Confirm".to_span().gray(),
            ]),
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                "Cancel (Discard key)".to_span().gray(),
            ]),
            Line::from_iter([
                "[".to_span().magenta(),
                "Ctrl+C".to_span().gray(),
                "]".to_span().magenta(),
                "Copy to clipboard".to_span().gray(),
            ]),
        ];

        for (button, area) in buttons.iter().zip(buttons_area) {
            button.render(area, buf);
        }

        Paragraph::new(&**self.key())
            .block(Block::bordered())
            .yellow()
            .render(key_area, buf);
    }
}

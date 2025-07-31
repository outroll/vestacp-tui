use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{Block, BorderType, Widget};

use crate::ui::widgets::modal::{ShouldQuit, modal_block};

#[derive(Debug)]
pub struct Help;

impl Help {
    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(event: &Event) -> ShouldQuit {
        matches!(
            event,
            Event::Key(KeyEvent {
                code: KeyCode::Char('q' | 'h') | KeyCode::Esc | KeyCode::Enter,
                ..
            })
        )
    }
}

impl Widget for &Help {
    #[allow(clippy::cast_possible_truncation)]
    #[allow(clippy::from_iter_instead_of_collect)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = Rect {
            x: area.width / 6,
            y: area.height / 6,
            width: area.width * 2 / 3,
            height: area.height * 2 / 3,
        };

        let area = modal_block(
            area,
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title("Help"),
            buf,
        );

        let help_text = [
            ("h", "Show/Hide this help menu"),
            ("a", "Add Property"),
            ("d", "Delete Property"),
            ("e", "Edit Property Name"),
            ("k", "Get Deployment Key"),
            ("q", "Quit the application"),
            ("Up/Down", "Navigate"),
            ("Enter", "Select/Confirm"),
            ("Esc", "Cancel/Close Modal"),
        ];

        let formatted_help_text: Vec<_> = help_text
            .iter()
            .map(|(key, text)| {
                (
                    Line::from_iter([
                        "[".to_span().magenta(),
                        Span::raw(*key).bold(),
                        "]".to_span().magenta(),
                    ]),
                    Line::raw(*text),
                )
            })
            .collect();

        let max_len_key_text = formatted_help_text
            .iter()
            .map(|(key_line, _)| key_line.width())
            .max()
            .unwrap_or(0); // Provide a default value in case the iterator is empty.

        let col_constraints = [
            Constraint::Length(max_len_key_text as u16),
            Constraint::Min(0),
        ];

        let [keys_area, text_area] = Layout::horizontal(col_constraints).areas(area);

        Text::from_iter(formatted_help_text.iter().map(|(key, _)| key.clone()))
            .right_aligned()
            .render(keys_area, buf);
        Text::from_iter(formatted_help_text.into_iter().map(|(_, text)| text))
            .left_aligned()
            .render(text_area, buf);
    }
}

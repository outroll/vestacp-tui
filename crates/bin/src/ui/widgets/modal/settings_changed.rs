use async_trait::async_trait;
use crossterm::event::Event;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, BorderType, Paragraph};

use vestacp_lite_lib::models::AutoUpdateSetting;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

#[derive(Debug)]
pub struct SettingsChanged {
    new_setting: AutoUpdateSetting,
}

impl SettingsChanged {
    pub fn new(new_setting: AutoUpdateSetting) -> Self {
        Self { new_setting }
    }
}

impl Widget for &SettingsChanged {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [paragraph_area, buttons_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);

        let message = format!("Auto-update setting changed to: {}", self.new_setting);

        Paragraph::new(message).render(paragraph_area, buf);

        Line::from_iter([
            "Press ".to_span().reset_style(),
            "any key".to_span().reset().bold(),
            " to close.".to_span().reset_style(),
        ])
        .render(buttons_area, buf);
    }
}

#[async_trait]
impl Modal for SettingsChanged {
    async fn handle_event(
        &mut self,
        event: &Event,
        _state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        Ok(match event {
            Event::Key(_) => ModalAction::Close,
            _ => ModalAction::None,
        })
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered()
                .border_type(BorderType::Double)
                .title("Settings Changed")
                .bold()
                .green(),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());
    }

    fn popup_area(&self, area: Rect) -> Rect {
        const WIDTH_RATIO: u16 = 3;
        const HEIGHT: u16 = 5;

        let width = area.width / WIDTH_RATIO;
        Rect {
            x: (area.width - width) / 2,
            y: (area.height - HEIGHT) / 2,
            width,
            height: HEIGHT,
        }
    }
}

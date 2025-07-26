use itertools::Itertools as _;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Paragraph, Widget};

use crate::models::Property;

pub struct PropertyDetails<'a>(pub Option<&'a Property>);

impl<'a> Widget for &PropertyDetails<'a> {
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer)
    where
        Self: Sized,
    {
        Paragraph::new(match self.0 {
            None => Text::raw("Select a property to view details.").dim(),
            Some(property) => Text::raw(format!(
                "Name: {}\nDomain: {}\nAliases:{}\nTemplate: {}\nCustom Params: {}",
                property.name,
                property.domain,
                property.aliases.iter().join(";"),
                property.template,
                property.custom_params
            )),
        })
        .block(Block::bordered().title("Property Details"))
        .render(area, buf)
    }
}

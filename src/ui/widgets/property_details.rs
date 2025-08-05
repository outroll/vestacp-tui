use itertools::Itertools as _;
use ratatui::prelude::*;
use ratatui::widgets::{Paragraph, Widget};

use crate::models::Property;

pub struct PropertyDetails<'a>(pub Option<&'a Property>);

impl Widget for &PropertyDetails<'_> {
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
                property
                    .template
                    .read()
                    .expect("Only one thread should run for now")
                    .name,
                property.custom_params
            )),
        })
        .render(area, buf);
    }
}

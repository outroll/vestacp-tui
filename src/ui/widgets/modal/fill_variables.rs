use std::collections::HashMap;

use itertools::Itertools as _;
use ratatui::{
    crossterm::event::{Event, KeyEvent},
    prelude::*,
    widgets::{Block, HighlightSpacing, Row, Table, TableState},
};
use tui_input::Input;

use crate::{
    models::Property,
    ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block},
    util::Cursor,
};

#[derive(Debug, Clone)]
pub struct FillVariables {
    property: Property,
    inputs: Cursor<(String, Cursor<(String, Input)>)>,
    state: TableState,
}

impl FillVariables {
    pub fn new<T, U, ContainerName, VarName, VarValue>(
        vars_with_defaults: T,
        property: Property,
    ) -> Self
    where
        T: IntoIterator<Item = (ContainerName, U)>,
        U: IntoIterator<Item = (VarName, Option<VarValue>)>,
        ContainerName: Into<String>,
        VarName: Into<String>,
        VarValue: Into<String>,
    {
        let inputs = vars_with_defaults
            .into_iter()
            .map(|(container_name, vars)| {
                (
                    container_name.into(),
                    Cursor::new(
                        vars.into_iter()
                            .map(|(var_name, var_value)| {
                                (
                                    var_name.into(),
                                    Input::new(var_value.map(Into::into).unwrap_or_default()),
                                )
                            })
                            .sorted_by(|(a, _), (b, _)| a.cmp(b)),
                    ),
                )
            })
            .sorted_by(|(a, _), (b, _)| a.cmp(b));
        Self {
            inputs: Cursor::new(inputs),
            property,
            state: TableState::default(),
        }
    }

    fn popup_area(area: Rect) -> Rect {
        Rect {
            x: area.width / 4,
            y: area.height / 4,
            width: area.width / 2,
            height: 17,
        }
    }

    #[must_use]
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    pub(crate) fn handle_event(&mut self, event: &Event) -> Option<HashMap<String, String>> {
        let Event::Key(KeyEvent { code: key, .. }) = event else {
            return None;
        };
        None
    }
}

#[allow(clippy::cast_possible_truncation)]
impl Widget for &mut FillVariables {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            FillVariables::popup_area(area),
            Block::bordered().title("Template variables"),
            buf,
        );

        let table = Table::default()
            .rows(self.inputs.items.iter().flat_map(|(container_name, vars)| {
                vars.items.iter().map(|(var_name, var_value)| {
                    Row::new([container_name, var_name, var_value.value()])
                })
            }))
            .widths([
                Constraint::Length(
                    self.inputs
                        .items
                        .iter()
                        .map(|(i, _)| i.len())
                        .max()
                        .unwrap_or_default() as u16,
                ),
                Constraint::Length(
                    self.inputs
                        .items
                        .iter()
                        .flat_map(|(_, c)| c.items.iter().map(|(n, _)| n.len()))
                        .max()
                        .unwrap_or_default() as u16,
                ),
                Constraint::Min(10),
            ])
            .highlight_spacing(HighlightSpacing::Always)
            .cell_highlight_style(Style::default().bg(Color::Yellow).bold());

        StatefulWidget::render(table, area, buf, &mut self.state);
    }
}

impl Modal for FillVariables {
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    fn handle_event(&mut self, event: &Event, _state: &mut ModalStateAccess) -> ModalAction {
        // TODO: Implement variable filling logic
        ModalAction::Close
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title("Fill Variables"),
            f.buffer_mut(),
        );
        // TODO: Implement rendering
    }

    fn popup_area(&self, area: Rect) -> Rect {
        area // TODO: Implement proper popup area calculation
    }
}

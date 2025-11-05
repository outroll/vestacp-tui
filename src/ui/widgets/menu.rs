use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::Block;

/// Information about how content is paginated
struct PaginationInfo {
    items_per_page: usize,
    total_pages: usize,
    total_items: usize,
}

/// A paginated menu widget that displays context-aware actions.
/// Automatically handles pagination when actions don't fit in available width.
#[derive(Debug)]
pub struct PaginatedMenu<'a> {
    pub content: &'a [(KeyEvent, &'a str)],
    pub title: &'a str,
    page: usize,
}

impl<'a> PaginatedMenu<'a> {
    /// Create a new paginated menu with the given content and title.
    pub fn new(content: &'a [(KeyEvent, &'a str)], title: &'a str) -> Self {
        Self {
            content,
            title,
            page: 0,
        }
    }

    /// Cycle to the next page, wrapping around to the first page if at the end.
    pub fn cycle_page(&mut self) {
        if self.content.is_empty() {
            return;
        }

        // We'll calculate total pages in render, but for now just increment
        // The actual page will be clamped during render
        self.page = self.page.wrapping_add(1);
    }

    /// Get an iterator for the current page's items
    fn current_page_items(&self, items_per_page: usize) -> impl Iterator<Item = &(KeyEvent, &'a str)> {
        let start = self.page * items_per_page;
        self.content.iter().skip(start).take(items_per_page)
    }

    /// Format a `KeyEvent` with modifiers (e.g., "c-b" for Ctrl+B, "s-u" for Shift+U)
    fn format_key(event: &KeyEvent) -> String {
        let mut parts = Vec::new();

        // Add modifiers in order: ctrl, shift, alt
        if event.modifiers.contains(KeyModifiers::CONTROL) {
            parts.push("c");
        }
        if event.modifiers.contains(KeyModifiers::SHIFT) {
            parts.push("s");
        }
        if event.modifiers.contains(KeyModifiers::ALT) {
            parts.push("a");
        }

        // Add the key itself
        let key_str = match event.code {
            KeyCode::Enter => "↵".to_string(),
            KeyCode::Tab => "⇥".to_string(),
            KeyCode::BackTab => "⇤".to_string(),
            KeyCode::Up => "↑".to_string(),
            KeyCode::Down => "↓".to_string(),
            KeyCode::Left => "←".to_string(),
            KeyCode::Right => "→".to_string(),
            KeyCode::Char(c) => c.to_string(),
            other => format!("{other:?}"),
        };
        parts.push(&key_str);

        parts.join("-")
    }

    /// Format a single action as "Action: k" where k is bold, returning owned spans
    fn format_action_spans(event: &KeyEvent, action: &str) -> Vec<Span<'static>> {
        let key_display = Self::format_key(event);
        let action_owned = action.to_string();

        vec![
            Span::raw(action_owned),
            Span::raw(": "),
            Span::raw(key_display).bold(),
        ]
    }

    /// Calculate how many actions fit in the given width and return pagination info.
    fn calculate_pagination(&mut self, available_width: u16) -> PaginationInfo {
        if self.content.is_empty() {
            return PaginationInfo {
                items_per_page: 0,
                total_pages: 0,
                total_items: 0,
            };
        }

        let separator_width = 3; // " | "
        let mut current_width = 0;
        let mut items_per_page = 0;

        // Calculate items per page by iterating and checking widths
        for (event, action) in self.content {
            let spans = PaginatedMenu::format_action_spans(event, action);
            let line = Line::from(spans);
            let item_width = line.width() as u16;
            let total_width = if items_per_page == 0 {
                item_width
            } else {
                current_width + separator_width + item_width
            };

            // Reserve space for page indicator (e.g., "More: . [1/3]" = ~17 chars)
            let reserved = if self.content.len() > 1 { 20 } else { 0 };

            if total_width + reserved <= available_width {
                current_width = total_width;
                items_per_page += 1;
            } else {
                break;
            }
        }

        // Ensure at least one item per page
        if items_per_page == 0 {
            items_per_page = 1;
        }

        // Calculate total pages
        let total_items = self.content.len();
        let total_pages = total_items.div_ceil(items_per_page);

        // Clamp current page
        if total_pages > 0 {
            self.page %= total_pages;
        }

        PaginationInfo {
            items_per_page,
            total_pages,
            total_items,
        }
    }
}

impl Widget for &mut PaginatedMenu<'_> {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // First, render the block with the title
        let block = Block::bordered().title_top(self.title);
        let inner_area = block.inner(area);
        block.render(area, buf);

        // Get pagination info
        let info = self.calculate_pagination(inner_area.width);

        if info.total_items == 0 {
            return;
        }

        // Build left-aligned content (regular actions) using iterator
        let left_spans: Vec<Span> = self
            .current_page_items(info.items_per_page)
            .enumerate()
            .flat_map(|(i, (event, action))| {
                let mut spans = Vec::new();
                if i > 0 {
                    spans.push(" | ".to_span().dim());
                }
                spans.extend(PaginatedMenu::format_action_spans(event, action));
                spans
            })
            .collect();

        let left_line = Line::from(left_spans);

        // Build right-aligned pagination indicator if multiple pages
        if info.total_pages > 1 {
            let indicator = format!("More: . [{}/{}]", self.page + 1, info.total_pages);
            let right_line = Line::from(vec![Span::raw(indicator).dim()]);

            // Calculate positions
            let left_width = left_line.width();
            let right_width = right_line.width();
            let available_width = inner_area.width as usize;

            // Render left-aligned content
            let left_area = Rect {
                x: inner_area.x,
                y: inner_area.y,
                width: left_width.min(available_width.saturating_sub(right_width + 1)) as u16,
                height: 1,
            };
            left_line.render(left_area, buf);

            // Render right-aligned pagination indicator
            if available_width > right_width {
                let right_area = Rect {
                    x: inner_area.x + (available_width - right_width) as u16,
                    y: inner_area.y,
                    width: right_width as u16,
                    height: 1,
                };
                right_line.render(right_area, buf);
            }
        } else {
            // No pagination, just render the left content
            left_line.render(inner_area, buf);
        }
    }
}

use ratatui::prelude::*;
use ratatui::widgets::canvas::{Canvas, Line};

/// Renders a Braille-typed version of the `VestaCP` logo in a Canvas
pub struct Logomark {
    pub bg: Color,
}

impl Widget for &Logomark {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // Terminal fonts aren't square, but a 2.0 aspect ratio is a good bet for most monospace fonts
        // How wide is a char's relative to height
        let font_ratio = 0.5;
        let available_width = f64::from(area.width);
        let available_height = f64::from(area.height);

        let max_width = available_width.min(available_height / font_ratio);
        let max_height = max_width * font_ratio;

        // Sign are guaranteed to be positive, since it comes from an u16.
        // Similarly, truncation cannot occur since all operations taken will decrease the value.
        #[allow(clippy::cast_sign_loss)]
        #[allow(clippy::cast_possible_truncation)]
        let square_width = max_width.round() as u16;
        #[allow(clippy::cast_sign_loss)]
        #[allow(clippy::cast_possible_truncation)]
        let square_height = max_height.round() as u16;

        let square_area = Rect {
            x: area.x + (area.width - square_width) / 2,
            y: area.y + (area.height - square_height) / 2,
            width: square_width,
            height: square_height,
        };

        Canvas::default()
            .x_bounds([0.0, 1.0])
            .y_bounds([0.0, 1.0])
            .background_color(self.bg)
            .paint(|ctx| {
                // Draw a diamond
                let color = Color::White;
                let points = [(0.0, 0.5), (0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)];

                for windows in points.windows(2) {
                    if let &[(x1, y1), (x2, y2)] = windows {
                        ctx.draw(&Line {
                            color,
                            x1,
                            y1,
                            x2,
                            y2,
                        });
                    } else {
                        unreachable!("Windows of 2 should always generate an iterable of size 2")
                    }
                }

                // Filled triangle inside the bottom half of the diamond
                let margin = 0.25;
                let top_left = (margin, 0.5);
                let top_right = (1.0 - margin, 0.5);
                let bottom = (0.5, margin);

                // Fill the triangle by drawing horizontal lines between edges
                // Simple scanline fill between edges
                // Times 6 because it uses sixels
                let steps = (square_area.height / 2) * 6;
                for i in 0..=steps {
                    let t = f64::from(i) / f64::from(steps);
                    let y = top_left.1 - t * (top_left.1 - bottom.1);
                    // Find x coords where the line intersects the triangle
                    let mut intersections: Vec<_> = [
                        (top_left, top_right),
                        (top_left, bottom),
                        (top_right, bottom),
                    ]
                    .into_iter()
                    .filter_map(|(c1, c2)| x_for_intersection(y, c1, c2))
                    .collect();

                    if intersections.len() >= 2 {
                        intersections.sort_by(|a, b| a.partial_cmp(b).unwrap());
                        let x1 = intersections[0];
                        let x2 = intersections[intersections.len() - 1];
                        ctx.draw(&Line {
                            color,
                            x1,
                            y1: y,
                            x2,
                            y2: y,
                        });
                    }
                }
            })
            .render(square_area, buf);
    }
}

/// Checks if the y coordinate of a point lies within the bounds of a (horizontal) line segment, and returns where in the line segment it intersects.
fn x_for_intersection(y: f64, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> Option<f64> {
    let min = y1.min(y2);
    let max = y1.max(y2);
    if y >= min && y <= max && (y2 - y1).abs() > 1e-10 {
        Some(x1 + (y - y1) * (x2 - x1) / (y2 - y1))
    } else {
        None
    }
}

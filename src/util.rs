/// A cursor to navigate through a list of items.
#[derive(Debug)]
pub struct Cursor<T>
where
    T: std::fmt::Debug,
{
    items: Vec<T>,
    pos: usize,
}

impl<T> Cursor<T>
where
    T: std::fmt::Debug,
{
    pub fn new<I>(items: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self {
            items: items.into_iter().collect(),
            pos: 0,
        }
    }

    pub fn current(&self) -> Option<&T> {
        self.items.get(self.pos)
    }

    pub fn next(&mut self) -> Option<&T> {
        if self.pos < self.items.len().saturating_sub(1) {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.pos > 0 {
            self.pos = self.pos.saturating_sub(1);
            self.current()
        } else {
            None
        }
    }

    pub fn peek_next(&self) -> Option<&T> {
        self.items.get(self.pos + 1)
    }

    pub fn peek_previous(&self) -> Option<&T> {
        self.items.get(self.pos.wrapping_sub(1))
    }
}

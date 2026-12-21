//! Windows in the order they were last in front, for a system that only says which is now.

/// Most recently in front first. One not yet seen in front goes last.
#[derive(Clone, Debug)]
pub struct Recent<T>(Vec<T>);

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Recent<T> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.0.iter()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.0.iter_mut()
    }

    pub fn opened(&mut self, item: T) {
        self.0.push(item);
    }

    /// The one `is` picks came to the front.
    pub fn raise(&mut self, is: impl Fn(&T) -> bool) {
        if let Some(at) = self.0.iter().position(is) {
            self.0[..=at].rotate_right(1);
        }
    }

    /// The ones `is` picks closed.
    pub fn closed(&mut self, is: impl Fn(&T) -> bool) {
        self.0.retain(|item| !is(item));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_in_front_leads_and_the_rest_keep_their_order() {
        let mut recent = Recent::new();
        for name in ["a", "b", "c", "d"] {
            recent.opened(name);
        }
        let order = |recent: &Recent<&'static str>| recent.iter().copied().collect::<String>();
        recent.raise(|&name| name == "c");
        assert_eq!(order(&recent), "cabd");
        recent.raise(|&name| name == "d");
        assert_eq!(order(&recent), "dcab");
        recent.raise(|&name| name == "d");
        assert_eq!(order(&recent), "dcab");
        recent.raise(|&name| name == "gone");
        recent.closed(|&name| name == "c");
        assert_eq!(order(&recent), "dab");
    }
}

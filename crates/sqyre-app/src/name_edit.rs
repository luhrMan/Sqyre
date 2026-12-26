//! A name field: what it names, and what was typed over the saved name.

/// A name being typed, which Enter saves.
pub struct NameEdit<T> {
    /// What is being named.
    of: Option<T>,
    pub(crate) saved: String,
    pub text: String,
}

impl<T> Default for NameEdit<T> {
    fn default() -> Self {
        Self {
            of: None,
            saved: String::new(),
            text: String::new(),
        }
    }
}

impl<T: Copy + PartialEq> NameEdit<T> {
    /// Show the name `of` has now, keeping what was typed over it. While
    /// that name is the saved one, the text is the user's as typed, spaces
    /// around it included.
    pub(crate) fn follow(&mut self, of: T, name: &str) {
        let typed_over = self.is_dirty() && self.text.trim() != name;
        let keep = self.of == Some(of) && (self.saved == name || typed_over);
        self.of = Some(of);
        if self.saved != name {
            self.saved = name.to_string();
        }
        if !keep && self.text != name {
            self.text = name.to_string();
        }
    }

    /// Name nothing, dropping what was typed.
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn of(&self) -> Option<T> {
        self.of
    }

    /// Whether a name was typed that is not the saved one.
    pub(crate) fn is_dirty(&self) -> bool {
        self.of.is_some() && self.text.trim() != self.saved
    }

    /// Take back what was typed.
    pub(crate) fn revert(&mut self) {
        self.text = self.saved.clone();
    }
}

//! A name field: what it names, and what was typed over the saved name.

/// A name being typed, which Enter saves.
pub struct NameEdit<T> {
    /// What is being named.
    of: Option<T>,
    pub(crate) saved: String,
    pub text: String,
    /// Rename asked for its field, which has not taken the keyboard yet.
    pub asked_for: bool,
}

/// A name as its field edits it.
pub struct NameField<'a> {
    pub text: &'a mut String,
    /// Whether it takes the keyboard now; the field clears this.
    pub asked_for: &'a mut bool,
}

impl<T> Default for NameEdit<T> {
    fn default() -> Self {
        Self {
            of: None,
            saved: String::new(),
            text: String::new(),
            asked_for: false,
        }
    }
}

impl<T: Clone + PartialEq> NameEdit<T> {
    /// Show the name `of` has now, keeping what was typed over it. While
    /// that name is the saved one, the text is the user's as typed, spaces
    /// around it included.
    pub(crate) fn follow(&mut self, of: T, name: &str) {
        let typed_over = self.is_dirty() && self.text.trim() != name;
        let same = self.of.as_ref() == Some(&of);
        let keep = same && (self.saved == name || typed_over);
        self.asked_for &= same;
        self.of = Some(of);
        if self.saved != name {
            self.saved = name.to_string();
        }
        if !keep && self.text != name {
            self.text = name.to_string();
        }
    }

    /// Have its field take the keyboard when it next shows, the whole name
    /// selected.
    pub(crate) fn ask(&mut self) {
        self.asked_for = true;
    }

    /// The name as its field edits it.
    pub(crate) fn field(&mut self) -> NameField<'_> {
        NameField {
            text: &mut self.text,
            asked_for: &mut self.asked_for,
        }
    }

    /// Name nothing, dropping what was typed.
    pub(crate) fn close(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn of(&self) -> Option<T> {
        self.of.clone()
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

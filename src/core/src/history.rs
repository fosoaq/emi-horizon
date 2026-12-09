//! Recipe navigation history stack (exact port of EMI's `EmiHistory.java`, MIT).

/// Back/forward navigation stack for Recipe Screen views.
#[derive(Clone, Debug)]
pub struct History<T> {
    back_stack: Vec<T>,
    forward_stack: Vec<T>,
    current: Option<T>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self { back_stack: Vec::new(), forward_stack: Vec::new(), current: None }
    }
}

impl<T: PartialEq> History<T> {
    pub fn is_open(&self) -> bool {
        self.current.is_some()
    }

    pub fn current(&self) -> Option<&T> {
        self.current.as_ref()
    }

    pub fn current_mut(&mut self) -> Option<&mut T> {
        self.current.as_mut()
    }

    pub fn can_go_back(&self) -> bool {
        !self.back_stack.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward_stack.is_empty()
    }

    pub fn back_len(&self) -> usize {
        self.back_stack.len()
    }

    /// Open a new screen, pushing the current one onto the back stack and clearing forward history.
    pub fn open(&mut self, next: T) {
        if self.current.as_ref() == Some(&next) {
            return;
        }
        if let Some(prev) = self.current.replace(next) {
            self.back_stack.push(prev);
        }
        self.forward_stack.clear();
    }

    /// Navigate one step back (Backspace / Mouse Back).
    /// Returns `true` if still open (restored a previous view), or `false` if history was empty
    /// and the recipe screen is now closed.
    pub fn back(&mut self) -> bool {
        let Some(prev) = self.back_stack.pop() else {
            self.close();
            return false;
        };
        if let Some(cur) = self.current.replace(prev) {
            self.forward_stack.push(cur);
        }
        true
    }

    /// Navigate one step forward (Mouse Forward).
    pub fn forward(&mut self) -> bool {
        let Some(next) = self.forward_stack.pop() else {
            return false;
        };
        if let Some(cur) = self.current.replace(next) {
            self.back_stack.push(cur);
        }
        true
    }

    /// Close the recipe screen completely and clear all history (Escape / screen close).
    pub fn close(&mut self) {
        self.current = None;
        self.back_stack.clear();
        self.forward_stack.clear();
    }
}

//! Giving the focus back: what something that takes the keyboard (a dialog, a menu, a drop-down) remembers when it
//! opens, so the focus returns there when it closes.

use gpui::{App, WeakFocusHandle, Window};

/// The element that had the keyboard focus when something opened over it. Held weakly: an element that is gone
/// by then gets nothing back.
pub struct PreviousFocus(Option<WeakFocusHandle>);

impl PreviousFocus {
    /// What has the focus in `window` now.
    pub fn remember(window: &Window, cx: &App) -> Self {
        Self(window.focused(cx).map(|focus| focus.downgrade()))
    }

    /// Gives the focus back to the remembered element, if it still exists; with none remembered the focus stays.
    pub fn restore(self, window: &mut Window, cx: &mut App) {
        if let Some(focus) = self.0.and_then(|focus| focus.upgrade()) {
            window.focus(&focus, cx);
        }
    }
}

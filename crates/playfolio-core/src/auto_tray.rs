//! Auto-tray and restore-on-exit state machine (SRS FR-TR04..FR-TR10).

use std::collections::HashSet;

/// Continuous foreground grace period before auto-hiding (2 s, SRS FR-TR08).
pub const DEFAULT_FOREGROUND_GRACE_MS: u64 = 2_000;

/// Action emitted by [`AutoTrayStateMachine`] to the UI/tray controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoTrayAction {
    None,
    HideToTray { game_id: String },
    RestoreWindow { game_id: String },
}

/// Snapshot of the current foreground window state (`FR-TR04`, `FR-TR08`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundSample {
    /// Tracked `game_id` owning the foreground root window, or `None` if another app/Playfolio is foreground.
    pub foreground_game_id: Option<String>,
    /// True if the foreground window is minimized (`IsIconic`).
    pub is_minimized: bool,
    /// True if the foreground window is DWM-cloaked (`DWMWA_CLOAKED`).
    pub is_cloaked: bool,
}

/// Pure state machine governing auto-tray hiding, manual-override latch, and restore-on-exit.
#[derive(Debug, Clone)]
pub struct AutoTrayStateMachine {
    auto_tray_enabled: bool,
    restore_on_exit_enabled: bool,
    grace_ms: u64,
    window_visible: bool,
    session_locked: bool,
    auto_hidden_by_game: Option<String>,
    user_override_until_game_exit: bool,
    last_foreground_game_id: Option<String>,
    pending_game_id: Option<String>,
    pending_since_ms: Option<u64>,
}

impl AutoTrayStateMachine {
    /// Creates a new state machine with the given initial settings and window visibility.
    #[must_use]
    pub fn new(
        auto_tray_enabled: bool,
        restore_on_exit_enabled: bool,
        window_visible: bool,
    ) -> Self {
        Self {
            auto_tray_enabled,
            restore_on_exit_enabled,
            grace_ms: DEFAULT_FOREGROUND_GRACE_MS,
            window_visible,
            session_locked: false,
            auto_hidden_by_game: None,
            user_override_until_game_exit: false,
            last_foreground_game_id: None,
            pending_game_id: None,
            pending_since_ms: None,
        }
    }

    /// Updates toggle settings (`auto_tray_on_game`, `restore_on_game_exit`).
    pub fn update_settings(&mut self, auto_tray_enabled: bool, restore_on_exit_enabled: bool) {
        self.auto_tray_enabled = auto_tray_enabled;
        self.restore_on_exit_enabled = restore_on_exit_enabled;
        if !auto_tray_enabled {
            self.pending_game_id = None;
            self.pending_since_ms = None;
        }
    }

    /// Updates lock-screen / UAC / secure desktop state (`FR-TR10`).
    pub fn on_session_lock_changed(&mut self, locked: bool) {
        self.session_locked = locked;
        if locked {
            self.pending_game_id = None;
            self.pending_since_ms = None;
        }
    }

    /// Records a user-initiated Show (tray click or single-instance `show` wakeup, `FR-TR06`).
    ///
    /// If any tracked game is currently running, sets `user_override_until_game_exit = true`
    /// so the foreground hook does not immediately re-hide the window.
    pub fn on_user_show(&mut self, active_games: &HashSet<String>) {
        self.window_visible = true;
        self.auto_hidden_by_game = None;
        self.pending_game_id = None;
        self.pending_since_ms = None;
        if !active_games.is_empty() {
            self.user_override_until_game_exit = true;
        }
    }

    /// Records a manual close-to-tray by the user (`FR-TR09`).
    pub fn on_user_manual_close(&mut self) {
        self.window_visible = false;
        self.auto_hidden_by_game = None;
        self.pending_game_id = None;
        self.pending_since_ms = None;
    }

    /// Updates window visibility when an automatic restore completed.
    pub fn on_auto_restore_completed(&mut self) {
        self.window_visible = true;
        self.auto_hidden_by_game = None;
    }

    /// Processes a foreground state sample and returns an [`AutoTrayAction`] if the grace
    /// period has elapsed (`FR-TR04`, `FR-TR05`, `FR-TR08`).
    pub fn on_foreground_sample(
        &mut self,
        sample: &ForegroundSample,
        now_ms: u64,
    ) -> AutoTrayAction {
        if self.session_locked || !self.auto_tray_enabled || !self.window_visible {
            self.pending_game_id = None;
            self.pending_since_ms = None;
            return AutoTrayAction::None;
        }

        if self.user_override_until_game_exit {
            self.pending_game_id = None;
            self.pending_since_ms = None;
            return AutoTrayAction::None;
        }

        let effective_fg = if sample.is_minimized || sample.is_cloaked {
            None
        } else {
            sample.foreground_game_id.as_deref()
        };

        let Some(game_id) = effective_fg else {
            self.last_foreground_game_id = None;
            self.pending_game_id = None;
            self.pending_since_ms = None;
            return AutoTrayAction::None;
        };

        // Re-arm only on a transition of foreground into the game (`FR-TR08`).
        let is_same_pending = self.pending_game_id.as_deref() == Some(game_id);
        let transitioned_in = self.last_foreground_game_id.as_deref() != Some(game_id);

        if transitioned_in && !is_same_pending {
            self.last_foreground_game_id = Some(game_id.to_owned());
            self.pending_game_id = Some(game_id.to_owned());
            self.pending_since_ms = Some(now_ms);
            return AutoTrayAction::None;
        }

        if is_same_pending
            && let Some(since_ms) = self.pending_since_ms
            && now_ms.saturating_sub(since_ms) >= self.grace_ms
        {
            self.window_visible = false;
            self.auto_hidden_by_game = Some(game_id.to_owned());
            self.pending_game_id = None;
            self.pending_since_ms = None;
            return AutoTrayAction::HideToTray {
                game_id: game_id.to_owned(),
            };
        }

        AutoTrayAction::None
    }

    /// Handles a tracked game process exiting (`FR-TR06`, `FR-TR09`).
    ///
    /// Clears the manual-override latch once no tracked games remain running, and triggers
    /// restore-on-exit if enabled and the window was auto-hidden by that game.
    pub fn on_game_exited(
        &mut self,
        exited_game_id: &str,
        remaining_active_games: &HashSet<String>,
    ) -> AutoTrayAction {
        if self.last_foreground_game_id.as_deref() == Some(exited_game_id) {
            self.last_foreground_game_id = None;
        }
        if self.pending_game_id.as_deref() == Some(exited_game_id) {
            self.pending_game_id = None;
            self.pending_since_ms = None;
        }

        let was_overridden = self.user_override_until_game_exit;
        if remaining_active_games.is_empty() {
            self.user_override_until_game_exit = false;
        }

        if self.session_locked {
            return AutoTrayAction::None;
        }

        if self.restore_on_exit_enabled
            && !self.window_visible
            && !was_overridden
            && self.auto_hidden_by_game.as_deref() == Some(exited_game_id)
        {
            self.window_visible = true;
            self.auto_hidden_by_game = None;
            return AutoTrayAction::RestoreWindow {
                game_id: exited_game_id.to_owned(),
            };
        }

        if self.auto_hidden_by_game.as_deref() == Some(exited_game_id) {
            self.auto_hidden_by_game = None;
        }

        AutoTrayAction::None
    }

    /// Returns whether the manual-override latch is currently active.
    #[must_use]
    pub const fn is_user_override_active(&self) -> bool {
        self.user_override_until_game_exit
    }

    /// Returns the `game_id` that auto-hid the window, if any.
    #[must_use]
    pub fn auto_hidden_by_game(&self) -> Option<&str> {
        self.auto_hidden_by_game.as_deref()
    }
}

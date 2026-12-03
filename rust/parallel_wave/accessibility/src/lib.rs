//! Pure-Rust accessibility, live-region, reduced-motion, focus-preservation,
//! and unambiguous status-copy policy model and validator.
//!
//! Mirrors the offline workbench contract in `apps/crew_workspace/` without
//! requiring any browser renderer or external dependencies.

use std::fmt;

/// Policy validation errors for accessibility, motion, focus, and copy rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessibilityError {
    /// A status badge relies on color/glyph alone without a non-empty text label.
    ColorOnlyBadge,
    /// A status badge is missing its semantic color token.
    EmptyBadgeColorToken,
    /// A semantic status pill must remain independent of `--accent`.
    AccentColorUsedForSemanticBadge,
    /// A live-region announcement has empty or whitespace-only text.
    EmptyLiveAnnouncement,
    /// A state-change announcement used `LivePoliteness::Off`, suppressing screen readers.
    DisabledLiveRegionForStateChange,
    /// Reduced motion was requested, but animations, transitions, or transforms remain enabled.
    MotionNotReduced,
    /// Attempted to place or leave focus on a disabled primary action control.
    FocusTargetDisabled,
    /// The target status region is not programmatically focusable (requires `tabindex="-1"`).
    FocusTargetNotFocusable,
    /// Focus was moved away from a user-chosen control without an authorized transition.
    FocusYankedFromUser,
    /// Copy falsely claims a run is stopped or connected when stop is unconfirmed or contact is lost.
    MisleadingStopCopy {
        state: RunState,
        forbidden_phrase: String,
    },
    /// Copy invents completion ("Completed" / "Run complete" / "All planned steps finished")
    /// in a non-complete state.
    InventedCompletionCopy {
        state: RunState,
        forbidden_phrase: String,
    },
    /// Copy omits a required truthfulness phrase for the given state.
    MissingRequiredCopy {
        state: RunState,
        expected: &'static str,
    },
}

impl fmt::Display for AccessibilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ColorOnlyBadge => {
                write!(f, "status badge must include a non-empty text label (no color-only badges)")
            }
            Self::EmptyBadgeColorToken => write!(f, "status badge must specify a color token"),
            Self::AccentColorUsedForSemanticBadge => {
                write!(f, "semantic status badge must not derive its color from --accent")
            }
            Self::EmptyLiveAnnouncement => {
                write!(f, "live-region announcement text must not be empty")
            }
            Self::DisabledLiveRegionForStateChange => {
                write!(f, "state-change live announcement cannot use aria-live=\"off\"")
            }
            Self::MotionNotReduced => {
                write!(
                    f,
                    "prefers-reduced-motion: reduce requires animations, transitions, and transforms to be disabled"
                )
            }
            Self::FocusTargetDisabled => write!(f, "cannot focus a disabled control"),
            Self::FocusTargetNotFocusable => {
                write!(f, "status live region must have tabindex=\"-1\" to receive programmatic focus")
            }
            Self::FocusYankedFromUser => {
                write!(f, "focus must be preserved when user is focused outside the status region")
            }
            Self::MisleadingStopCopy {
                state,
                forbidden_phrase,
            } => write!(
                f,
                "misleading stop/connection copy \"{forbidden_phrase}\" is forbidden in state {state:?}"
            ),
            Self::InventedCompletionCopy {
                state,
                forbidden_phrase,
            } => write!(
                f,
                "invented completion copy \"{forbidden_phrase}\" is forbidden in state {state:?}"
            ),
            Self::MissingRequiredCopy { state, expected } => {
                write!(f, "copy for state {state:?} must include \"{expected}\"")
            }
        }
    }
}

impl std::error::Error for AccessibilityError {}

/// Canonical crew run lifecycle states from `apps/crew_workspace/workspace.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Idle,
    Running,
    StopRequested,
    StopConfirmed,
    RunComplete,
    ContactLost,
}

impl RunState {
    /// Human-readable status word matching `words` in `workspace.js`.
    pub const fn status_word(self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::Running => "Running",
            Self::StopRequested => "Stop requested",
            Self::StopConfirmed => "Stop confirmed",
            Self::RunComplete => "Run complete",
            Self::ContactLost => "Contact lost",
        }
    }

    /// Compact glyph paired with text labels (never used without text).
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Idle => "·",
            Self::Running => "▶",
            Self::StopRequested => "◌",
            Self::StopConfirmed => "■",
            Self::RunComplete => "✓",
            Self::ContactLost => "?",
        }
    }

    /// Primary status line shown in `#status`.
    pub fn status_line(self) -> String {
        format!("Demo mode · {}.", self.status_word())
    }
}

/// Semantic pill tones defined in `apps/crew_workspace/workbench.css`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Connected,
    Demo,
    Cli,
    Progress,
    Unavailable,
}

/// Non-color-only status badge model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBadge {
    pub tone: BadgeTone,
    pub text_label: String,
    pub glyph: Option<String>,
    pub color_token: String,
    pub uses_accent_color: bool,
    pub aria_label: Option<String>,
}

/// Builds a compliant, non-color-only [`StatusBadge`] for a [`RunState`].
pub fn badge_for_state(state: RunState) -> StatusBadge {
    let (tone, color_token) = match state {
        RunState::Idle => (BadgeTone::Progress, "--status-idle"),
        RunState::Running => (BadgeTone::Cli, "--status-cli"),
        RunState::StopRequested => (BadgeTone::Demo, "--status-pending"),
        RunState::StopConfirmed => (BadgeTone::Connected, "--status-done"),
        RunState::RunComplete => (BadgeTone::Connected, "--status-done"),
        RunState::ContactLost => (BadgeTone::Unavailable, "--status-error"),
    };
    let label = state.status_word().to_string();
    StatusBadge {
        tone,
        aria_label: Some(label.clone()),
        text_label: label,
        glyph: Some(state.glyph().to_string()),
        color_token: color_token.to_string(),
        uses_accent_color: false,
    }
}

/// Validates that a status badge conveys status via text (not color or glyph alone)
/// and keeps semantic pill colors independent of `--accent`.
pub fn validate_status_badge(badge: &StatusBadge) -> Result<(), AccessibilityError> {
    if badge.text_label.trim().is_empty() {
        return Err(AccessibilityError::ColorOnlyBadge);
    }
    if badge.color_token.trim().is_empty() {
        return Err(AccessibilityError::EmptyBadgeColorToken);
    }
    if badge.uses_accent_color {
        return Err(AccessibilityError::AccentColorUsedForSemanticBadge);
    }
    Ok(())
}

/// ARIA live-region politeness levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePoliteness {
    Off,
    Polite,
    Assertive,
}

/// A live-region announcement ready for `#status` (`role="status"`) or an alert region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRegionAnnouncement {
    pub role: &'static str,
    pub politeness: LivePoliteness,
    pub text: String,
    pub state: Option<RunState>,
    pub stop_requested_before_loss: bool,
}

/// Generates a truthful live-region announcement for a run state transition.
pub fn generate_live_announcement(
    state: RunState,
    stop_requested_before_loss: bool,
) -> LiveRegionAnnouncement {
    let (role, politeness, text) = match state {
        RunState::Idle => ("status", LivePoliteness::Polite, "Demo mode · Ready.".to_string()),
        RunState::Running => (
            "status",
            LivePoliteness::Polite,
            "Demo mode · Running.".to_string(),
        ),
        RunState::StopRequested => (
            "status",
            LivePoliteness::Polite,
            "Demo mode · Stop requested. Stop is not yet confirmed.".to_string(),
        ),
        RunState::StopConfirmed => (
            "status",
            LivePoliteness::Polite,
            "Demo mode · Stop confirmed. Completion not reported.".to_string(),
        ),
        RunState::RunComplete => (
            "status",
            LivePoliteness::Polite,
            "Demo mode · Run complete. All planned steps finished.".to_string(),
        ),
        RunState::ContactLost => {
            let suffix = if stop_requested_before_loss {
                " Stop is not confirmed."
            } else {
                ""
            };
            (
                "alert",
                LivePoliteness::Assertive,
                format!("Demo mode · Contact lost. Current activity is unknown.{suffix}"),
            )
        }
    };

    LiveRegionAnnouncement {
        role,
        politeness,
        text,
        state: Some(state),
        stop_requested_before_loss,
    }
}

/// Validates a live-region announcement for non-emptiness, active politeness,
/// and unambiguous state copy.
pub fn validate_live_announcement(
    announcement: &LiveRegionAnnouncement,
) -> Result<(), AccessibilityError> {
    if announcement.text.trim().is_empty() {
        return Err(AccessibilityError::EmptyLiveAnnouncement);
    }
    if announcement.state.is_some() && announcement.politeness == LivePoliteness::Off {
        return Err(AccessibilityError::DisabledLiveRegionForStateChange);
    }
    if let Some(state) = announcement.state {
        validate_state_copy(
            state,
            &announcement.text,
            announcement.stop_requested_before_loss,
        )?;
    }
    Ok(())
}

/// User motion preference corresponding to `(prefers-reduced-motion: reduce)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionPreference {
    NoPreference,
    Reduce,
}

/// Resulting animation/transition policy propagated to CSS & JS step fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionPolicy {
    pub allow_keyframe_animations: bool,
    pub allow_css_transitions: bool,
    pub allow_transforms: bool,
    pub use_instant_progress_fill: bool,
}

/// Propagates [`MotionPreference`] into a [`MotionPolicy`], matching
/// `workbench.css` `@media (prefers-reduced-motion: reduce)` and `workspace.js` `paintStep`.
pub const fn propagate_motion_preference(pref: MotionPreference) -> MotionPolicy {
    match pref {
        MotionPreference::NoPreference => MotionPolicy {
            allow_keyframe_animations: true,
            allow_css_transitions: true,
            allow_transforms: true,
            use_instant_progress_fill: false,
        },
        MotionPreference::Reduce => MotionPolicy {
            allow_keyframe_animations: false,
            allow_css_transitions: false,
            allow_transforms: false,
            use_instant_progress_fill: true,
        },
    }
}

/// Validates that a [`MotionPolicy`] respects [`MotionPreference::Reduce`].
pub const fn validate_motion_policy(
    pref: MotionPreference,
    policy: &MotionPolicy,
) -> Result<(), AccessibilityError> {
    if matches!(pref, MotionPreference::Reduce)
        && (policy.allow_keyframe_animations
            || policy.allow_css_transitions
            || policy.allow_transforms
            || !policy.use_instant_progress_fill)
    {
        return Err(AccessibilityError::MotionNotReduced);
    }
    Ok(())
}

/// Keyboard focus targets in the Crew Runs workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    StatusRegion,
    PrimaryAction,
    BotSelector(usize),
    Companion,
    Other,
}

/// Context needed to evaluate keyboard focus transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusContext {
    pub current_focus: FocusTarget,
    pub selected_session_matches: bool,
    pub primary_action_disabled: bool,
    pub status_region_tabindex: Option<i8>,
}

/// Events that can trigger focus management.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusEvent {
    StopInitiated,
    StopConfirmedAck,
    ContactLost,
    SessionSwitched(usize),
}

/// Validates that a focus target is focusable and enabled.
pub fn validate_focus_target(
    target: &FocusTarget,
    ctx: &FocusContext,
) -> Result<(), AccessibilityError> {
    match target {
        FocusTarget::StatusRegion => match ctx.status_region_tabindex {
            Some(-1) | Some(0) => Ok(()),
            _ => Err(AccessibilityError::FocusTargetNotFocusable),
        },
        FocusTarget::PrimaryAction => {
            if ctx.primary_action_disabled {
                Err(AccessibilityError::FocusTargetDisabled)
            } else {
                Ok(())
            }
        }
        FocusTarget::BotSelector(_) | FocusTarget::Companion | FocusTarget::Other => Ok(()),
    }
}

/// Resolves the next keyboard focus target, preserving user focus when appropriate
/// and matching `workspace.js` lines 46 and 63.
pub fn resolve_focus_target(
    event: FocusEvent,
    ctx: &FocusContext,
) -> Result<FocusTarget, AccessibilityError> {
    let next = match event {
        FocusEvent::StopInitiated | FocusEvent::ContactLost => FocusTarget::StatusRegion,
        FocusEvent::StopConfirmedAck => {
            if ctx.selected_session_matches && matches!(ctx.current_focus, FocusTarget::StatusRegion)
            {
                FocusTarget::PrimaryAction
            } else {
                ctx.current_focus
            }
        }
        FocusEvent::SessionSwitched(idx) => FocusTarget::BotSelector(idx),
    };
    validate_focus_target(&next, ctx)?;
    Ok(next)
}

/// Validates that a proposed focus transition does not yank focus away from a
/// user-chosen control during background acknowledgement.
pub fn validate_focus_preservation(
    event: FocusEvent,
    ctx: &FocusContext,
    proposed: FocusTarget,
) -> Result<(), AccessibilityError> {
    match event {
        FocusEvent::StopConfirmedAck => {
            if !ctx.selected_session_matches || !matches!(ctx.current_focus, FocusTarget::StatusRegion)
            {
                if !matches!(
                    (ctx.current_focus, proposed),
                    (FocusTarget::StatusRegion, FocusTarget::StatusRegion)
                        | (FocusTarget::PrimaryAction, FocusTarget::PrimaryAction)
                        | (FocusTarget::Companion, FocusTarget::Companion)
                        | (FocusTarget::Other, FocusTarget::Other)
                ) {
                    if let (FocusTarget::BotSelector(a), FocusTarget::BotSelector(b)) =
                        (ctx.current_focus, proposed)
                    {
                        if a == b {
                            return validate_focus_target(&proposed, ctx);
                        }
                    }
                    return Err(AccessibilityError::FocusYankedFromUser);
                }
            }
            validate_focus_target(&proposed, ctx)
        }
        _ => validate_focus_target(&proposed, ctx),
    }
}

/// Telemetry counts reported by the simulated controller/session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TelemetrySnapshot {
    pub completed_steps: usize,
    pub unresolved_stop: bool,
    pub last_reported_completed: Option<u64>,
    pub last_reported_in_flight: Option<u64>,
}

/// Rendered copy receipt for `#status`, `#known`, `#unknown`, and `#primary`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyReceipt {
    pub status_text: String,
    pub known_text: String,
    pub unknown_text: String,
    pub primary_button_label: String,
    pub primary_button_disabled: bool,
}

/// Builds the truthful, unambiguous copy receipt for a [`RunState`] and [`TelemetrySnapshot`],
/// matching `apps/crew_workspace/workspace.js` and `tests/crew_copy_browser.py`.
pub fn build_state_copy(state: RunState, telemetry: &TelemetrySnapshot) -> CopyReceipt {
    let status_text = state.status_line();

    let known_text = if state == RunState::RunComplete {
        "All planned steps finished.".to_string()
    } else if state == RunState::ContactLost {
        let completed = match telemetry.last_reported_completed {
            None => "No count reported.".to_string(),
            Some(n) => format!("Last reported: {n} completed."),
        };
        match telemetry.last_reported_in_flight {
            None => completed,
            Some(in_flight) => {
                let prefix = if telemetry.last_reported_completed.is_none() {
                    "No completed count reported."
                } else {
                    completed.as_str()
                };
                format!("{prefix} Last reported: {in_flight} in flight.")
            }
        }
    } else if telemetry.completed_steps > 0 {
        let noun = if telemetry.completed_steps == 1 {
            "action finished"
        } else {
            "actions finished"
        };
        let tail = if telemetry.unresolved_stop {
            "Earlier results were not undone."
        } else {
            "Results are listed in Activity."
        };
        format!("{} {noun}. {tail}", telemetry.completed_steps)
    } else if state == RunState::Idle {
        "No run has started.".to_string()
    } else {
        "No action has been reported complete.".to_string()
    };

    let unknown_text = match state {
        RunState::StopRequested => {
            "No new steps will start. Stop is not yet confirmed.".to_string()
        }
        RunState::StopConfirmed => {
            "No new steps will start. The step that already started has no confirmed result. Stop does not undo earlier actions."
                .to_string()
        }
        RunState::Running => "The current step has not reported a result.".to_string(),
        RunState::Idle => "No pending actions.".to_string(),
        RunState::RunComplete => "No outstanding simulated steps.".to_string(),
        RunState::ContactLost => {
            if telemetry.unresolved_stop {
                "Current activity is unknown. Stop is not confirmed.".to_string()
            } else {
                "Current activity is unknown.".to_string()
            }
        }
    };

    let (primary_button_label, primary_button_disabled) = match state {
        RunState::StopRequested => ("◌ Stop requested…".to_string(), true),
        RunState::Running => ("Stop run".to_string(), false),
        RunState::ContactLost => ("Contact lost".to_string(), true),
        RunState::Idle | RunState::StopConfirmed | RunState::RunComplete => {
            ("Start demo run".to_string(), false)
        }
    };

    CopyReceipt {
        status_text,
        known_text,
        unknown_text,
        primary_button_label,
        primary_button_disabled,
    }
}

/// Validates that any user-facing copy for `state` obeys the unambiguous stop/loss/unknown rules:
/// - Forbids false `"Stopped"` / `"Stop confirmed"` when state is `StopRequested` or `ContactLost`.
/// - Forbids invented `"Completed"` / `"Run complete"` / `"All planned steps finished"` when state
///   is not `RunComplete`.
/// - Requires explicit uncertainty/loss phrasing on `StopRequested` and `ContactLost`.
pub fn validate_state_copy(
    state: RunState,
    text: &str,
    stop_requested_before_loss: bool,
) -> Result<(), AccessibilityError> {
    let lower = text.to_ascii_lowercase();

    if state != RunState::RunComplete {
        for forbidden in [
            "run complete",
            "all planned steps finished",
            "completed",
        ] {
            if lower.contains(forbidden) {
                return Err(AccessibilityError::InventedCompletionCopy {
                    state,
                    forbidden_phrase: forbidden.to_string(),
                });
            }
        }
    }

    match state {
        RunState::StopRequested => {
            for forbidden in ["stopped", "stop confirmed"] {
                if lower.contains(forbidden) {
                    return Err(AccessibilityError::MisleadingStopCopy {
                        state,
                        forbidden_phrase: forbidden.to_string(),
                    });
                }
            }
            if !lower.contains("not yet confirmed") && !lower.contains("not confirmed") {
                return Err(AccessibilityError::MissingRequiredCopy {
                    state,
                    expected: "not confirmed / not yet confirmed",
                });
            }
        }
        RunState::ContactLost => {
            for forbidden in ["stopped", "stop confirmed", "contact restored", "connected"] {
                if lower.contains(forbidden) {
                    return Err(AccessibilityError::MisleadingStopCopy {
                        state,
                        forbidden_phrase: forbidden.to_string(),
                    });
                }
            }
            if !lower.contains("unknown") {
                return Err(AccessibilityError::MissingRequiredCopy {
                    state,
                    expected: "unknown",
                });
            }
            if stop_requested_before_loss && !lower.contains("not confirmed") {
                return Err(AccessibilityError::MissingRequiredCopy {
                    state,
                    expected: "not confirmed",
                });
            }
        }
        RunState::StopConfirmed => {
            if !lower.contains("stop confirmed") {
                return Err(AccessibilityError::MissingRequiredCopy {
                    state,
                    expected: "Stop confirmed",
                });
            }
        }
        RunState::Idle | RunState::Running | RunState::RunComplete => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_non_color_only_badges_for_all_states() {
        let states = [
            RunState::Idle,
            RunState::Running,
            RunState::StopRequested,
            RunState::StopConfirmed,
            RunState::RunComplete,
            RunState::ContactLost,
        ];
        for state in states {
            let badge = badge_for_state(state);
            assert!(
                validate_status_badge(&badge).is_ok(),
                "expected valid badge for {state:?}"
            );
            assert!(!badge.text_label.is_empty());
            assert!(!badge.uses_accent_color);
        }
    }

    #[test]
    fn counterexample_color_only_badge_without_text_label_rejected() {
        let badge = StatusBadge {
            tone: BadgeTone::Unavailable,
            text_label: "   ".to_string(),
            glyph: Some("?".to_string()),
            color_token: "--status-error".to_string(),
            uses_accent_color: false,
            aria_label: None,
        };
        assert_eq!(
            validate_status_badge(&badge),
            Err(AccessibilityError::ColorOnlyBadge)
        );
    }

    #[test]
    fn counterexample_accent_coupled_semantic_badge_rejected() {
        let badge = StatusBadge {
            tone: BadgeTone::Cli,
            text_label: "CLI only".to_string(),
            glyph: None,
            color_token: "--accent".to_string(),
            uses_accent_color: true,
            aria_label: None,
        };
        assert_eq!(
            validate_status_badge(&badge),
            Err(AccessibilityError::AccentColorUsedForSemanticBadge)
        );
    }

    #[test]
    fn valid_live_announcements_for_all_states() {
        for (state, stop_before_loss, expected_politeness) in [
            (RunState::Idle, false, LivePoliteness::Polite),
            (RunState::Running, false, LivePoliteness::Polite),
            (RunState::StopRequested, false, LivePoliteness::Polite),
            (RunState::StopConfirmed, false, LivePoliteness::Polite),
            (RunState::RunComplete, false, LivePoliteness::Polite),
            (RunState::ContactLost, false, LivePoliteness::Assertive),
            (RunState::ContactLost, true, LivePoliteness::Assertive),
        ] {
            let ann = generate_live_announcement(state, stop_before_loss);
            assert_eq!(ann.politeness, expected_politeness);
            assert!(
                validate_live_announcement(&ann).is_ok(),
                "expected valid announcement for {state:?}"
            );
        }
    }

    #[test]
    fn counterexample_empty_live_region_announcement_rejected() {
        let ann = LiveRegionAnnouncement {
            role: "status",
            politeness: LivePoliteness::Polite,
            text: " \n\t ".to_string(),
            state: Some(RunState::Idle),
            stop_requested_before_loss: false,
        };
        assert_eq!(
            validate_live_announcement(&ann),
            Err(AccessibilityError::EmptyLiveAnnouncement)
        );
    }

    #[test]
    fn counterexample_live_off_on_state_change_rejected() {
        let ann = LiveRegionAnnouncement {
            role: "status",
            politeness: LivePoliteness::Off,
            text: "Demo mode · Running.".to_string(),
            state: Some(RunState::Running),
            stop_requested_before_loss: false,
        };
        assert_eq!(
            validate_live_announcement(&ann),
            Err(AccessibilityError::DisabledLiveRegionForStateChange)
        );
    }

    #[test]
    fn reduced_motion_propagation_and_counterexample() {
        let reduced = propagate_motion_preference(MotionPreference::Reduce);
        assert!(!reduced.allow_keyframe_animations);
        assert!(!reduced.allow_css_transitions);
        assert!(!reduced.allow_transforms);
        assert!(reduced.use_instant_progress_fill);
        assert!(validate_motion_policy(MotionPreference::Reduce, &reduced).is_ok());

        let leaky = MotionPolicy {
            allow_keyframe_animations: true,
            allow_css_transitions: false,
            allow_transforms: false,
            use_instant_progress_fill: true,
        };
        assert_eq!(
            validate_motion_policy(MotionPreference::Reduce, &leaky),
            Err(AccessibilityError::MotionNotReduced)
        );
    }

    #[test]
    fn keyboard_focus_preservation_and_disabled_guard() {
        // Stop initiated moves focus to #status (tabindex="-1").
        let ctx_stop = FocusContext {
            current_focus: FocusTarget::PrimaryAction,
            selected_session_matches: true,
            primary_action_disabled: true,
            status_region_tabindex: Some(-1),
        };
        assert_eq!(
            resolve_focus_target(FocusEvent::StopInitiated, &ctx_stop),
            Ok(FocusTarget::StatusRegion)
        );

        // Stop confirmed returns focus to #primary only when selected session matches
        // and focus is still on #status.
        let ctx_ack_on_status = FocusContext {
            current_focus: FocusTarget::StatusRegion,
            selected_session_matches: true,
            primary_action_disabled: false,
            status_region_tabindex: Some(-1),
        };
        assert_eq!(
            resolve_focus_target(FocusEvent::StopConfirmedAck, &ctx_ack_on_status),
            Ok(FocusTarget::PrimaryAction)
        );

        // If user moved focus to Companion, ack must preserve Companion.
        let ctx_ack_elsewhere = FocusContext {
            current_focus: FocusTarget::Companion,
            selected_session_matches: true,
            primary_action_disabled: false,
            status_region_tabindex: Some(-1),
        };
        assert_eq!(
            resolve_focus_target(FocusEvent::StopConfirmedAck, &ctx_ack_elsewhere),
            Ok(FocusTarget::Companion)
        );
        assert_eq!(
            validate_focus_preservation(
                FocusEvent::StopConfirmedAck,
                &ctx_ack_elsewhere,
                FocusTarget::PrimaryAction
            ),
            Err(AccessibilityError::FocusYankedFromUser)
        );

        // Disabled primary button must never be focused.
        let ctx_disabled = FocusContext {
            current_focus: FocusTarget::StatusRegion,
            selected_session_matches: true,
            primary_action_disabled: true,
            status_region_tabindex: Some(-1),
        };
        assert_eq!(
            resolve_focus_target(FocusEvent::StopConfirmedAck, &ctx_disabled),
            Err(AccessibilityError::FocusTargetDisabled)
        );
    }

    #[test]
    fn truthful_state_copy_matches_crew_copy_browser_contract() {
        let empty = TelemetrySnapshot::default();

        let ready = build_state_copy(RunState::Idle, &empty);
        assert_eq!(ready.status_text, "Demo mode · Ready.");
        assert_eq!(ready.known_text, "No run has started.");

        let stop_req = build_state_copy(RunState::StopRequested, &empty);
        assert_eq!(stop_req.status_text, "Demo mode · Stop requested.");
        assert_eq!(
            stop_req.unknown_text,
            "No new steps will start. Stop is not yet confirmed."
        );
        assert!(stop_req.primary_button_disabled);
        assert!(validate_state_copy(RunState::StopRequested, &stop_req.unknown_text, false).is_ok());

        let stop_conf = build_state_copy(RunState::StopConfirmed, &empty);
        assert_eq!(stop_conf.status_text, "Demo mode · Stop confirmed.");
        assert_eq!(
            stop_conf.unknown_text,
            "No new steps will start. The step that already started has no confirmed result. Stop does not undo earlier actions."
        );
        assert!(!stop_conf.primary_button_disabled);

        let complete = build_state_copy(RunState::RunComplete, &empty);
        assert_eq!(complete.status_text, "Demo mode · Run complete.");
        assert_eq!(complete.known_text, "All planned steps finished.");

        let lost = build_state_copy(
            RunState::ContactLost,
            &TelemetrySnapshot {
                completed_steps: 0,
                unresolved_stop: true,
                last_reported_completed: Some(0),
                last_reported_in_flight: Some(1),
            },
        );
        assert_eq!(lost.status_text, "Demo mode · Contact lost.");
        assert_eq!(
            lost.known_text,
            "Last reported: 0 completed. Last reported: 1 in flight."
        );
        assert_eq!(
            lost.unknown_text,
            "Current activity is unknown. Stop is not confirmed."
        );
        assert!(lost.primary_button_disabled);
        assert!(validate_state_copy(RunState::ContactLost, &lost.unknown_text, true).is_ok());
    }

    #[test]
    fn counterexample_misleading_stopped_on_stop_requested_rejected() {
        let err = validate_state_copy(
            RunState::StopRequested,
            "Demo mode · Stopped. No new steps will start.",
            false,
        );
        assert_eq!(
            err,
            Err(AccessibilityError::MisleadingStopCopy {
                state: RunState::StopRequested,
                forbidden_phrase: "stopped".to_string(),
            })
        );
    }

    #[test]
    fn counterexample_misleading_stopped_on_contact_lost_rejected() {
        let err = validate_state_copy(
            RunState::ContactLost,
            "Contact lost. Stopped. Current activity is unknown.",
            true,
        );
        assert_eq!(
            err,
            Err(AccessibilityError::MisleadingStopCopy {
                state: RunState::ContactLost,
                forbidden_phrase: "stopped".to_string(),
            })
        );
    }

    #[test]
    fn counterexample_invented_completed_on_stop_confirmation_rejected() {
        let err = validate_state_copy(
            RunState::StopConfirmed,
            "Stop confirmed. Task completed.",
            false,
        );
        assert_eq!(
            err,
            Err(AccessibilityError::InventedCompletionCopy {
                state: RunState::StopConfirmed,
                forbidden_phrase: "completed".to_string(),
            })
        );
    }
}

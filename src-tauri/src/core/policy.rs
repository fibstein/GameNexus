//! Central default-deny mutation policy (spec §1 consent model, §4).
//!
//! Every native mutation must go through [`execute`]. The [`MutationPermit`] token can only be
//! created by [`PolicyGuard::check`], and [`NativeAction::apply`] requires it, so an action cannot
//! be applied without passing the guard.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PerformanceMode {
    Disabled,
    MonitorOnly,
    CustomOptimization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionKind {
    PowerPlan,
    ProcessPriority,
    CloseApplication,
    GraphicsConfigEdit,
    WindowPlacement,
    DisplayMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalPolicy {
    /// Global kill switch. While true, no mutation of any kind is allowed (fail closed).
    pub never_modify_system_settings: bool,
    /// Separate explicit permission for closing applications.
    pub allow_application_closing: bool,
    /// Separate explicit permission for editing game graphics configuration.
    pub allow_graphics_config_edits: bool,
    /// Window placement is opt-in, default off.
    pub window_placement_enabled: bool,
}

impl Default for GlobalPolicy {
    fn default() -> Self {
        Self {
            never_modify_system_settings: true,
            allow_application_closing: false,
            allow_graphics_config_edits: false,
            window_placement_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePolicy {
    pub mode: PerformanceMode,
    /// Actions the user explicitly granted for this game. Only meaningful in CUSTOM_OPTIMIZATION.
    pub granted_actions: BTreeSet<ActionKind>,
}

impl Default for GamePolicy {
    fn default() -> Self {
        Self {
            mode: PerformanceMode::MonitorOnly,
            granted_actions: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PolicyDenial {
    #[error("global kill switch (neverModifySystemSettings) is on")]
    GlobalKillSwitch,
    #[error("performance mode {0:?} does not allow mutations")]
    ModeDoesNotAllowMutation(PerformanceMode),
    #[error("action {0:?} was not granted for this game")]
    ActionNotGranted(ActionKind),
    #[error("action {0:?} requires a separate global permission that is off")]
    GlobalPermissionMissing(ActionKind),
}

/// Proof that the guard approved one specific action. Cannot be constructed outside this module.
#[derive(Debug)]
pub struct MutationPermit {
    action: ActionKind,
}

impl MutationPermit {
    pub fn action(&self) -> ActionKind {
        self.action
    }
}

pub struct PolicyGuard;

impl PolicyGuard {
    pub fn check(
        global: &GlobalPolicy,
        game: &GamePolicy,
        action: ActionKind,
    ) -> Result<MutationPermit, PolicyDenial> {
        if global.never_modify_system_settings {
            return Err(PolicyDenial::GlobalKillSwitch);
        }
        if game.mode != PerformanceMode::CustomOptimization {
            return Err(PolicyDenial::ModeDoesNotAllowMutation(game.mode));
        }
        let global_ok = match action {
            ActionKind::CloseApplication => global.allow_application_closing,
            ActionKind::GraphicsConfigEdit => global.allow_graphics_config_edits,
            ActionKind::WindowPlacement => global.window_placement_enabled,
            ActionKind::PowerPlan | ActionKind::ProcessPriority | ActionKind::DisplayMode => true,
        };
        if !global_ok {
            return Err(PolicyDenial::GlobalPermissionMissing(action));
        }
        if !game.granted_actions.contains(&action) {
            return Err(PolicyDenial::ActionNotGranted(action));
        }
        Ok(MutationPermit { action })
    }
}

/// A native side effect. Real implementations arrive with the modules that need them (Boost,
/// Displays); Phase 0 only uses fakes.
pub trait NativeAction {
    type Output;
    type Error;
    fn kind(&self) -> ActionKind;
    fn apply(&mut self, permit: &MutationPermit) -> Result<Self::Output, Self::Error>;
}

#[derive(Debug, thiserror::Error)]
pub enum ExecuteError<E> {
    #[error("denied by policy: {0}")]
    Denied(PolicyDenial),
    #[error("action failed: {0}")]
    Failed(E),
}

/// The only sanctioned way to run a [`NativeAction`]: policy is checked immediately before apply.
pub fn execute<A: NativeAction>(
    global: &GlobalPolicy,
    game: &GamePolicy,
    action: &mut A,
) -> Result<A::Output, ExecuteError<A::Error>> {
    let permit = PolicyGuard::check(global, game, action.kind()).map_err(ExecuteError::Denied)?;
    action.apply(&permit).map_err(ExecuteError::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ACTIONS: [ActionKind; 6] = [
        ActionKind::PowerPlan,
        ActionKind::ProcessPriority,
        ActionKind::CloseApplication,
        ActionKind::GraphicsConfigEdit,
        ActionKind::WindowPlacement,
        ActionKind::DisplayMode,
    ];

    struct FakeAction {
        kind: ActionKind,
        native_calls: usize,
    }

    impl FakeAction {
        fn new(kind: ActionKind) -> Self {
            Self {
                kind,
                native_calls: 0,
            }
        }
    }

    impl NativeAction for FakeAction {
        type Output = ();
        type Error = ();
        fn kind(&self) -> ActionKind {
            self.kind
        }
        fn apply(&mut self, permit: &MutationPermit) -> Result<(), ()> {
            assert_eq!(permit.action(), self.kind);
            self.native_calls += 1;
            Ok(())
        }
    }

    fn fully_permissive() -> (GlobalPolicy, GamePolicy) {
        (
            GlobalPolicy {
                never_modify_system_settings: false,
                allow_application_closing: true,
                allow_graphics_config_edits: true,
                window_placement_enabled: true,
            },
            GamePolicy {
                mode: PerformanceMode::CustomOptimization,
                granted_actions: ALL_ACTIONS.into_iter().collect(),
            },
        )
    }

    fn native_calls_for_all(global: &GlobalPolicy, game: &GamePolicy) -> usize {
        ALL_ACTIONS
            .into_iter()
            .map(|kind| {
                let mut action = FakeAction::new(kind);
                let _ = execute(global, game, &mut action);
                action.native_calls
            })
            .sum()
    }

    #[test]
    fn defaults_produce_zero_native_calls() {
        assert_eq!(
            native_calls_for_all(&GlobalPolicy::default(), &GamePolicy::default()),
            0
        );
    }

    #[test]
    fn global_kill_switch_overrides_everything() {
        let (mut global, game) = fully_permissive();
        global.never_modify_system_settings = true;
        assert_eq!(native_calls_for_all(&global, &game), 0);
        assert_eq!(
            PolicyGuard::check(&global, &game, ActionKind::PowerPlan).unwrap_err(),
            PolicyDenial::GlobalKillSwitch
        );
    }

    #[test]
    fn monitor_only_and_disabled_produce_zero_native_calls() {
        for mode in [PerformanceMode::MonitorOnly, PerformanceMode::Disabled] {
            let (global, mut game) = fully_permissive();
            game.mode = mode;
            assert_eq!(native_calls_for_all(&global, &game), 0, "{mode:?}");
        }
    }

    #[test]
    fn custom_mode_requires_per_action_grant() {
        let (global, mut game) = fully_permissive();
        game.granted_actions = [ActionKind::PowerPlan].into_iter().collect();
        assert_eq!(native_calls_for_all(&global, &game), 1);
        assert_eq!(
            PolicyGuard::check(&global, &game, ActionKind::ProcessPriority).unwrap_err(),
            PolicyDenial::ActionNotGranted(ActionKind::ProcessPriority)
        );
    }

    #[test]
    fn closing_and_config_edits_and_placement_need_separate_global_permission() {
        for (kind, revoke) in [
            (
                ActionKind::CloseApplication,
                (|g: &mut GlobalPolicy| g.allow_application_closing = false)
                    as fn(&mut GlobalPolicy),
            ),
            (ActionKind::GraphicsConfigEdit, |g| {
                g.allow_graphics_config_edits = false
            }),
            (ActionKind::WindowPlacement, |g| {
                g.window_placement_enabled = false
            }),
        ] {
            let (mut global, game) = fully_permissive();
            revoke(&mut global);
            assert_eq!(
                PolicyGuard::check(&global, &game, kind).unwrap_err(),
                PolicyDenial::GlobalPermissionMissing(kind)
            );
        }
    }

    #[test]
    fn revocation_blocks_new_mutations() {
        let (global, mut game) = fully_permissive();
        let mut action = FakeAction::new(ActionKind::PowerPlan);
        execute(&global, &game, &mut action).unwrap();
        game.granted_actions.remove(&ActionKind::PowerPlan);
        assert!(execute(&global, &game, &mut action).is_err());
        assert_eq!(action.native_calls, 1);
    }
}

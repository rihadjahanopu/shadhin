//! Deterministic, zero-panic cross-platform auto-activation and fallback state machine.
//!
//! Enforces strict Single Source of Truth invariants (`#![deny(unsafe_code)]`, zero OS/UI
//! handles, zero keystroke logging):
//! - Explicit user precedence (`ManualOverride`, per-app overrides, `auto_activate = false`).
//! - Secure/password field bypass (`SecureInputActive`).
//! - Loop & race immunity (focus-epoch counter, debounce window, cooldown, re-entrancy guard).
//! - Bounded multi-tier escalation (`Tier1Primary` -> `Tier2Reconcile` -> `Tier3Fallback` -> `Tier4Degraded`).

/// Maximum per-app override rules retained from configuration.
pub const MAX_APP_OVERRIDES: usize = 64;

/// Escalation tiers shared across Windows TSF, Linux (X11/Wayland/Flatpak), and macOS IMK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ActivationTier {
    /// Primary in-process/native protocol activation (TSF profile, IBus/Fcitx5/Wayland, TIS select).
    Tier1Primary = 1,
    /// Session/focus reconciliation (Win profile re-apply, Linux new-app env, macOS wake re-query).
    Tier2Reconcile = 2,
    /// Restricted/sandbox fallback (Win session activation handoff, Linux Flatpak/portal, macOS shortcut/diag).
    Tier3Fallback = 3,
    /// Non-blocking degraded state with manual trigger / status indicator only.
    Tier4Degraded = 4,
}

impl ActivationTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tier1Primary => "tier1_primary",
            Self::Tier2Reconcile => "tier2_reconcile",
            Self::Tier3Fallback => "tier3_fallback",
            Self::Tier4Degraded => "tier4_degraded",
        }
    }

    pub fn next_fallback(self) -> Option<Self> {
        match self {
            Self::Tier1Primary => Some(Self::Tier2Reconcile),
            Self::Tier2Reconcile => Some(Self::Tier3Fallback),
            Self::Tier3Fallback => Some(Self::Tier4Degraded),
            Self::Tier4Degraded => None,
        }
    }
}

/// Explicit state machine lifecycle for auto-activation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationState {
    Idle,
    Detecting,
    Activating(ActivationTier),
    Active(ActivationTier),
    Cooldown,
    ManualOverride,
    Degraded,
}

impl ActivationState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Detecting => "detecting",
            Self::Activating(_) => "activating",
            Self::Active(_) => "active",
            Self::Cooldown => "cooldown",
            Self::ManualOverride => "manual_override",
            Self::Degraded => "degraded",
        }
    }

    pub fn tier(self) -> Option<ActivationTier> {
        match self {
            Self::Activating(t) | Self::Active(t) => Some(t),
            Self::Degraded => Some(ActivationTier::Tier4Degraded),
            Self::Idle | Self::Detecting | Self::Cooldown | Self::ManualOverride => None,
        }
    }
}

/// Recoverable, typed error codes (privacy-safe: never carries text, keystrokes, or paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivationErrorCode {
    None,
    DisabledByUser,
    SecureInputActive,
    AppOverrideEnglish,
    PermissionDenied,
    SandboxRestricted,
    HostUnavailable,
    TransientBusy,
    Timeout,
    ConfigCorrupted,
    ReentrancyBlocked,
    RetryBudgetExhausted,
    StaleFocusEpoch,
    UnsupportedEnvironment,
}

impl ActivationErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::DisabledByUser => "disabled_by_user",
            Self::SecureInputActive => "secure_input_active",
            Self::AppOverrideEnglish => "app_override_english",
            Self::PermissionDenied => "permission_denied",
            Self::SandboxRestricted => "sandbox_restricted",
            Self::HostUnavailable => "host_unavailable",
            Self::TransientBusy => "transient_busy",
            Self::Timeout => "timeout",
            Self::ConfigCorrupted => "config_corrupted",
            Self::ReentrancyBlocked => "reentrancy_blocked",
            Self::RetryBudgetExhausted => "retry_budget_exhausted",
            Self::StaleFocusEpoch => "stale_focus_epoch",
            Self::UnsupportedEnvironment => "unsupported_environment",
        }
    }

    /// Returns whether retrying within the same tier can succeed without escalating immediately.
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::TransientBusy | Self::Timeout)
    }
}

/// Per-application / per-window activation rule mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppOverrideMode {
    /// Never auto-activate Bengali in this application (user may still toggle manually).
    ForceEnglish,
    /// Allow auto-activation to switch into Bengali when requested.
    ForceBangla,
    /// Never auto-switch on focus; leave active mode untouched.
    ManualOnly,
}

impl AppOverrideMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ForceEnglish => "english",
            Self::ForceBangla => "bangla",
            Self::ManualOnly => "manual",
        }
    }

    pub fn from_config_str(val: &str) -> Option<Self> {
        match val.trim().to_ascii_lowercase().as_str() {
            "english" | "en" | "off" | "disable" | "disabled" => Some(Self::ForceEnglish),
            "bangla" | "bn" | "on" | "enable" | "enabled" => Some(Self::ForceBangla),
            "manual" | "ignore" => Some(Self::ManualOnly),
            _ => None,
        }
    }
}

/// Persistent user-precedence configuration stored under `activation.*` in `settings.ini`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationConfig {
    /// Whether automatic IM registration/reconciliation is allowed at startup and safe boundaries.
    pub auto_activate: bool,
    /// Cooldown duration (seconds) after a manual switch before auto-activation may act again.
    pub manual_override_cooldown_secs: u32,
    /// Always bypass composition in password/PIN/secure-input/disabled fields.
    pub respect_secure_fields: bool,
    /// Sanitized `(lowercase_app_id, mode)` overrides (bounded to `MAX_APP_OVERRIDES`).
    pub app_overrides: Vec<(String, AppOverrideMode)>,
}

impl Default for ActivationConfig {
    fn default() -> Self {
        Self {
            auto_activate: true,
            manual_override_cooldown_secs: 60,
            respect_secure_fields: true,
            app_overrides: Vec::new(),
        }
    }
}

impl ActivationConfig {
    pub fn override_for(&self, app_id: &str) -> Option<AppOverrideMode> {
        let needle = sanitize_app_id(app_id);
        if needle.is_empty() {
            return None;
        }
        self.app_overrides
            .iter()
            .find(|(pattern, _)| needle == *pattern || needle.contains(pattern.as_str()))
            .map(|(_, mode)| *mode)
    }

    pub fn to_ini_value(&self) -> String {
        let mut out = String::new();
        for (i, (app, mode)) in self
            .app_overrides
            .iter()
            .take(MAX_APP_OVERRIDES)
            .enumerate()
        {
            let clean = sanitize_app_id(app);
            if clean.is_empty() {
                continue;
            }
            if i > 0 && !out.is_empty() {
                out.push(',');
            }
            out.push_str(&clean);
            out.push('=');
            out.push_str(mode.as_str());
        }
        out
    }

    pub fn parse_app_overrides(raw: &str) -> Vec<(String, AppOverrideMode)> {
        let mut out: Vec<(String, AppOverrideMode)> = Vec::new();
        for part in raw.split(',') {
            if out.len() >= MAX_APP_OVERRIDES {
                break;
            }
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let app = sanitize_app_id(k);
            let Some(mode) = AppOverrideMode::from_config_str(v) else {
                continue;
            };
            if app.is_empty() {
                continue;
            }
            if let Some((_, existing)) = out.iter_mut().find(|(a, _)| a == &app) {
                *existing = mode;
            } else {
                out.push((app, mode));
            }
        }
        out
    }
}

/// Runtime timing & retry budget policy for [`ActivationMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationPolicy {
    pub auto_activate: bool,
    pub respect_secure_fields: bool,
    pub max_retries_per_tier: u8,
    pub base_backoff_ms: u64,
    pub max_backoff_ms: u64,
    pub failure_cooldown_ms: u64,
    pub manual_override_cooldown_ms: u64,
    pub focus_debounce_ms: u64,
    pub attempt_timeout_ms: u64,
    pub app_overrides: Vec<(String, AppOverrideMode)>,
}

impl Default for ActivationPolicy {
    fn default() -> Self {
        Self {
            auto_activate: true,
            respect_secure_fields: true,
            max_retries_per_tier: 2,
            base_backoff_ms: 500,
            max_backoff_ms: 300_000, // 5 min cap
            failure_cooldown_ms: 30_000,
            manual_override_cooldown_ms: 60_000,
            focus_debounce_ms: 120,
            attempt_timeout_ms: 1_500,
            app_overrides: Vec::new(),
        }
    }
}

impl From<&ActivationConfig> for ActivationPolicy {
    fn from(cfg: &ActivationConfig) -> Self {
        Self {
            auto_activate: cfg.auto_activate,
            respect_secure_fields: cfg.respect_secure_fields,
            manual_override_cooldown_ms: u64::from(
                cfg.manual_override_cooldown_secs.clamp(5, 3600),
            )
            .saturating_mul(1_000),
            app_overrides: cfg.app_overrides.clone(),
            ..Self::default()
        }
    }
}

/// Immutable request context passed into [`ActivationMachine::evaluate_and_activate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationRequest<'a> {
    pub app_id: &'a str,
    pub secure_input: bool,
    pub user_initiated: bool,
    pub sandbox_restricted: bool,
    pub focus_epoch: u64,
    pub now_ms: u64,
}

/// Structured, privacy-safe transition outcome emitted by the state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationOutcome {
    pub state: ActivationState,
    pub tier: Option<ActivationTier>,
    pub error_code: ActivationErrorCode,
    pub focus_epoch: u64,
    pub cooldown_until_ms: u64,
    pub attempts_made: u32,
}

/// Result of one panic-free adapter tier probe/attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierResult {
    Activated,
    Failed(ActivationErrorCode),
}

/// Thin OS adapter boundary implemented by Windows TSF, Linux (X11/Wayland/Flatpak), macOS IMK,
/// and unit-test mocks. Must never panic or store raw OS/UI handles inside `bangla-core`.
pub trait ActivationAdapter {
    /// Checks whether the OS environment is reachable before attempting activation.
    fn detect_available_tier(
        &mut self,
        sandbox_restricted: bool,
    ) -> Result<ActivationTier, ActivationErrorCode>;

    /// Executes one bounded activation attempt for `tier` within `timeout_ms`.
    fn try_activate_tier(
        &mut self,
        tier: ActivationTier,
        focus_epoch: u64,
        timeout_ms: u64,
    ) -> TierResult;

    /// Returns the latest observed focus epoch (detects mid-flight focus changes cleanly).
    fn current_focus_epoch(&self) -> u64;
}

/// Structured snapshot exposed to `shadhin doctor --json` and diagnostics UI (zero PII/text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationDiagnostic {
    pub state: ActivationState,
    pub active_tier: Option<ActivationTier>,
    pub last_error_code: ActivationErrorCode,
    pub focus_epoch: u64,
    pub cooldown_remaining_ms: u64,
    pub consecutive_failures: u32,
    pub override_count: usize,
    pub auto_activate: bool,
    pub respect_secure_fields: bool,
}

/// Pure, allocation-free-on-hot-path deterministic activation state machine.
#[derive(Debug, Clone)]
pub struct ActivationMachine {
    policy: ActivationPolicy,
    state: ActivationState,
    last_error: ActivationErrorCode,
    focus_epoch: u64,
    last_focus_change_ms: u64,
    cooldown_until_ms: u64,
    consecutive_failures: u32,
    in_flight: bool,
}

impl Default for ActivationMachine {
    fn default() -> Self {
        Self::new(ActivationPolicy::default())
    }
}

impl ActivationMachine {
    pub fn new(policy: ActivationPolicy) -> Self {
        Self {
            policy,
            state: ActivationState::Idle,
            last_error: ActivationErrorCode::None,
            focus_epoch: 0,
            last_focus_change_ms: 0,
            cooldown_until_ms: 0,
            consecutive_failures: 0,
            in_flight: false,
        }
    }

    pub fn update_policy(&mut self, policy: ActivationPolicy) {
        self.policy = policy;
        if !self.policy.auto_activate && !matches!(self.state, ActivationState::ManualOverride) {
            self.state = ActivationState::Idle;
            self.last_error = ActivationErrorCode::DisabledByUser;
        }
    }

    pub fn state(&self) -> ActivationState {
        self.state
    }

    pub fn focus_epoch(&self) -> u64 {
        self.focus_epoch
    }

    pub fn last_error(&self) -> ActivationErrorCode {
        self.last_error
    }

    pub fn cooldown_remaining_ms(&self, now_ms: u64) -> u64 {
        self.cooldown_until_ms.saturating_sub(now_ms)
    }

    /// Computes capped exponential backoff cleanly using saturating math (never overflows).
    pub fn backoff_ms_for_failure(&self, failure_count: u32) -> u64 {
        let base = self.policy.base_backoff_ms.max(100);
        let cap = self.policy.max_backoff_ms.max(base);
        let shift = failure_count.saturating_sub(1).min(16);
        base.saturating_mul(1u64 << shift).min(cap)
    }

    /// Returns whether Shadhin may safely intercept keystrokes in the active focused context.
    pub fn can_intercept_keys(
        &self,
        app_id: &str,
        secure_input: bool,
    ) -> Result<(), ActivationErrorCode> {
        if self.policy.respect_secure_fields && secure_input {
            return Err(ActivationErrorCode::SecureInputActive);
        }
        let needle = sanitize_app_id(app_id);
        if !needle.is_empty()
            && self.policy.app_overrides.iter().any(|(p, m)| {
                *m == AppOverrideMode::ForceEnglish && (needle == *p || needle.contains(p.as_str()))
            })
        {
            return Err(ActivationErrorCode::AppOverrideEnglish);
        }
        Ok(())
    }

    /// Records a focus transition, increments `focus_epoch`, and returns the new epoch.
    pub fn on_focus_change(&mut self, app_id: &str, secure_input: bool, now_ms: u64) -> u64 {
        self.focus_epoch = self.focus_epoch.saturating_add(1);
        self.last_focus_change_ms = now_ms;
        if let Err(code) = self.can_intercept_keys(app_id, secure_input) {
            self.last_error = code;
        }
        self.focus_epoch
    }

    /// Records an explicit manual switch by the user so auto-activation backs off immediately.
    pub fn on_manual_user_switch(&mut self, now_ms: u64) {
        self.focus_epoch = self.focus_epoch.saturating_add(1);
        self.state = ActivationState::ManualOverride;
        self.last_error = ActivationErrorCode::None;
        self.consecutive_failures = 0;
        self.cooldown_until_ms = now_ms.saturating_add(self.policy.manual_override_cooldown_ms);
    }

    /// Resets transient failure/cooldown state on sleep/wake, lock/unlock, or RDP reconnect.
    pub fn on_environment_change(&mut self, now_ms: u64) {
        self.focus_epoch = self.focus_epoch.saturating_add(1);
        self.last_focus_change_ms = now_ms;
        if !matches!(self.state, ActivationState::ManualOverride) {
            self.state = ActivationState::Idle;
            self.cooldown_until_ms = 0;
            self.consecutive_failures = 0;
            self.last_error = ActivationErrorCode::None;
        }
    }

    /// Evaluates user precedence, secure-input bypass, debounce, cooldown, and re-entrancy,
    /// then escalates safely across `Tier1 -> Tier2 -> Tier3 -> Tier4Degraded`.
    pub fn evaluate_and_activate(
        &mut self,
        adapter: &mut dyn ActivationAdapter,
        req: ActivationRequest<'_>,
    ) -> ActivationOutcome {
        if self.in_flight {
            return self.outcome(ActivationErrorCode::ReentrancyBlocked, 0);
        }
        if req.focus_epoch < self.focus_epoch {
            return self.outcome(ActivationErrorCode::StaleFocusEpoch, 0);
        }
        if req.focus_epoch > self.focus_epoch {
            self.focus_epoch = req.focus_epoch;
        }

        // Secure fields ALWAYS win, even for user-initiated auto-activation attempts.
        if self.policy.respect_secure_fields && req.secure_input {
            self.last_error = ActivationErrorCode::SecureInputActive;
            return self.outcome(ActivationErrorCode::SecureInputActive, 0);
        }

        // Explicit user-initiated toggle clears ManualOverride / Cooldown / Degraded cleanly.
        if !req.user_initiated {
            if !self.policy.auto_activate {
                self.last_error = ActivationErrorCode::DisabledByUser;
                return self.outcome(ActivationErrorCode::DisabledByUser, 0);
            }

            let needle = sanitize_app_id(req.app_id);
            if !needle.is_empty() {
                if let Some((_, mode)) = self
                    .policy
                    .app_overrides
                    .iter()
                    .find(|(p, _)| needle == *p || needle.contains(p.as_str()))
                {
                    if matches!(
                        mode,
                        AppOverrideMode::ForceEnglish | AppOverrideMode::ManualOnly
                    ) {
                        self.last_error = ActivationErrorCode::AppOverrideEnglish;
                        return self.outcome(ActivationErrorCode::AppOverrideEnglish, 0);
                    }
                }
            }

            if matches!(self.state, ActivationState::ManualOverride) {
                if req.now_ms < self.cooldown_until_ms {
                    return self.outcome(ActivationErrorCode::DisabledByUser, 0);
                }
                self.state = ActivationState::Idle;
            }

            if req.now_ms < self.cooldown_until_ms {
                return self.outcome(self.last_error, 0);
            }

            if self.last_focus_change_ms > 0
                && req.now_ms.saturating_sub(self.last_focus_change_ms)
                    < self.policy.focus_debounce_ms
            {
                return self.outcome(ActivationErrorCode::TransientBusy, 0);
            }
        } else {
            self.cooldown_until_ms = 0;
            if matches!(self.state, ActivationState::ManualOverride) {
                self.state = ActivationState::Idle;
            }
        }

        self.in_flight = true;
        self.state = ActivationState::Detecting;
        let result = self.run_bounded_escalation(adapter, req);
        self.in_flight = false;
        result
    }

    fn run_bounded_escalation(
        &mut self,
        adapter: &mut dyn ActivationAdapter,
        req: ActivationRequest<'_>,
    ) -> ActivationOutcome {
        let start_tier = match adapter.detect_available_tier(req.sandbox_restricted) {
            Ok(tier) => tier,
            Err(code) => {
                return self.record_degraded(code, req.now_ms, 0);
            }
        };

        let mut tier = if req.sandbox_restricted && start_tier < ActivationTier::Tier3Fallback {
            ActivationTier::Tier3Fallback
        } else {
            start_tier
        };

        let mut attempts_made = 0u32;
        let mut last_err = ActivationErrorCode::RetryBudgetExhausted;
        let max_retries = self.policy.max_retries_per_tier.min(3);

        loop {
            if tier == ActivationTier::Tier4Degraded {
                return self.record_degraded(last_err, req.now_ms, attempts_made);
            }
            self.state = ActivationState::Activating(tier);

            let mut tier_failed_code = ActivationErrorCode::HostUnavailable;
            for attempt in 0..=max_retries {
                // Abort immediately if focus moved while activating so we never fight the user.
                if adapter.current_focus_epoch() != req.focus_epoch {
                    self.state = ActivationState::Cooldown;
                    self.last_error = ActivationErrorCode::StaleFocusEpoch;
                    self.cooldown_until_ms =
                        req.now_ms.saturating_add(self.policy.focus_debounce_ms);
                    return self.outcome(ActivationErrorCode::StaleFocusEpoch, attempts_made);
                }

                attempts_made = attempts_made.saturating_add(1);
                match adapter.try_activate_tier(
                    tier,
                    req.focus_epoch,
                    self.policy.attempt_timeout_ms,
                ) {
                    TierResult::Activated => {
                        // Re-verify epoch after activation so a mid-flight focus switch never commits stale state.
                        if adapter.current_focus_epoch() != req.focus_epoch {
                            self.state = ActivationState::Cooldown;
                            self.last_error = ActivationErrorCode::StaleFocusEpoch;
                            self.cooldown_until_ms =
                                req.now_ms.saturating_add(self.policy.focus_debounce_ms);
                            return self
                                .outcome(ActivationErrorCode::StaleFocusEpoch, attempts_made);
                        }
                        self.state = ActivationState::Active(tier);
                        self.last_error = ActivationErrorCode::None;
                        self.consecutive_failures = 0;
                        self.cooldown_until_ms = 0;
                        return self.outcome(ActivationErrorCode::None, attempts_made);
                    }
                    TierResult::Failed(code) => {
                        tier_failed_code = code;
                        last_err = code;
                        if !code.is_retryable() || attempt == max_retries {
                            break;
                        }
                    }
                }
            }

            if tier_failed_code == ActivationErrorCode::DisabledByUser
                || tier_failed_code == ActivationErrorCode::SecureInputActive
            {
                self.state = ActivationState::Idle;
                self.last_error = tier_failed_code;
                return self.outcome(tier_failed_code, attempts_made);
            }

            match tier.next_fallback() {
                Some(next) => tier = next,
                None => return self.record_degraded(last_err, req.now_ms, attempts_made),
            }
        }
    }

    fn record_degraded(
        &mut self,
        code: ActivationErrorCode,
        now_ms: u64,
        attempts_made: u32,
    ) -> ActivationOutcome {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        let backoff = self
            .backoff_ms_for_failure(self.consecutive_failures)
            .max(self.policy.failure_cooldown_ms);
        let clamped_backoff =
            backoff.min(self.policy.max_backoff_ms.max(self.policy.base_backoff_ms));
        self.cooldown_until_ms = now_ms.saturating_add(clamped_backoff);
        self.state = ActivationState::Degraded;
        self.last_error = code;
        self.outcome(code, attempts_made)
    }

    fn outcome(&self, error_code: ActivationErrorCode, attempts_made: u32) -> ActivationOutcome {
        ActivationOutcome {
            state: self.state,
            tier: self.state.tier(),
            error_code,
            focus_epoch: self.focus_epoch,
            cooldown_until_ms: self.cooldown_until_ms,
            attempts_made,
        }
    }

    pub fn diagnostic_snapshot(&self, now_ms: u64) -> ActivationDiagnostic {
        ActivationDiagnostic {
            state: self.state,
            active_tier: self.state.tier(),
            last_error_code: self.last_error,
            focus_epoch: self.focus_epoch,
            cooldown_remaining_ms: self.cooldown_remaining_ms(now_ms),
            consecutive_failures: self.consecutive_failures,
            override_count: self.policy.app_overrides.len(),
            auto_activate: self.policy.auto_activate,
            respect_secure_fields: self.policy.respect_secure_fields,
        }
    }
}

/// Sanitizes an application identifier to lowercase ASCII/safe punctuation (`<= 64` chars).
pub fn sanitize_app_id(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
        .take(64)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockAdapter {
        start_tier: Result<ActivationTier, ActivationErrorCode>,
        tier_results: Vec<(ActivationTier, TierResult)>,
        live_epoch: u64,
        calls: Vec<ActivationTier>,
        reenter: bool,
    }

    impl MockAdapter {
        fn new(start_tier: ActivationTier, results: Vec<(ActivationTier, TierResult)>) -> Self {
            Self {
                start_tier: Ok(start_tier),
                tier_results: results,
                live_epoch: 1,
                calls: Vec::new(),
                reenter: false,
            }
        }
    }

    impl ActivationAdapter for MockAdapter {
        fn detect_available_tier(
            &mut self,
            _sandbox_restricted: bool,
        ) -> Result<ActivationTier, ActivationErrorCode> {
            self.start_tier
        }

        fn try_activate_tier(
            &mut self,
            tier: ActivationTier,
            _focus_epoch: u64,
            _timeout_ms: u64,
        ) -> TierResult {
            self.calls.push(tier);
            if self.reenter {
                self.live_epoch = self.live_epoch.saturating_add(1);
            }
            if let Some(pos) = self.tier_results.iter().position(|(t, _)| *t == tier) {
                self.tier_results.remove(pos).1
            } else {
                TierResult::Failed(ActivationErrorCode::HostUnavailable)
            }
        }

        fn current_focus_epoch(&self) -> u64 {
            self.live_epoch
        }
    }

    #[test]
    fn fallback_escalation_tier1_to_tier4_never_panics() {
        let mut machine = ActivationMachine::new(ActivationPolicy {
            max_retries_per_tier: 1,
            focus_debounce_ms: 0,
            ..ActivationPolicy::default()
        });
        let epoch = machine.on_focus_change("gedit", false, 1_000);
        let mut adapter = MockAdapter::new(
            ActivationTier::Tier1Primary,
            vec![
                (
                    ActivationTier::Tier1Primary,
                    TierResult::Failed(ActivationErrorCode::TransientBusy),
                ),
                (
                    ActivationTier::Tier1Primary,
                    TierResult::Failed(ActivationErrorCode::HostUnavailable),
                ),
                (
                    ActivationTier::Tier2Reconcile,
                    TierResult::Failed(ActivationErrorCode::PermissionDenied),
                ),
                (
                    ActivationTier::Tier3Fallback,
                    TierResult::Failed(ActivationErrorCode::SandboxRestricted),
                ),
            ],
        );
        adapter.live_epoch = epoch;

        let out = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "gedit",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 1_000,
            },
        );
        assert_eq!(out.state, ActivationState::Degraded);
        assert_eq!(out.tier, Some(ActivationTier::Tier4Degraded));
        assert_eq!(out.error_code, ActivationErrorCode::SandboxRestricted);
        assert!(out.cooldown_until_ms > 1_000);
        assert_eq!(
            adapter.calls,
            vec![
                ActivationTier::Tier1Primary,
                ActivationTier::Tier1Primary,
                ActivationTier::Tier2Reconcile,
                ActivationTier::Tier3Fallback,
            ]
        );

        // Cooldown immediately blocks spam retries.
        let blocked = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "gedit",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 1_050,
            },
        );
        assert_eq!(blocked.attempts_made, 0);
        assert_eq!(blocked.state, ActivationState::Degraded);
    }

    #[test]
    fn manual_override_and_cooldown_prevent_ping_pong() {
        let mut machine = ActivationMachine::new(ActivationPolicy {
            manual_override_cooldown_ms: 60_000,
            focus_debounce_ms: 0,
            ..ActivationPolicy::default()
        });
        machine.on_manual_user_switch(5_000);
        let epoch = machine.focus_epoch();
        let mut adapter = MockAdapter::new(
            ActivationTier::Tier1Primary,
            vec![(ActivationTier::Tier1Primary, TierResult::Activated)],
        );
        adapter.live_epoch = epoch;

        let suppressed = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "code",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 10_000,
            },
        );
        assert_eq!(suppressed.state, ActivationState::ManualOverride);
        assert_eq!(suppressed.attempts_made, 0);
        assert!(adapter.calls.is_empty());

        // Explicit user-initiated toggle overrides cooldown immediately.
        let resumed = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "code",
                secure_input: false,
                user_initiated: true,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 10_100,
            },
        );
        assert_eq!(
            resumed.state,
            ActivationState::Active(ActivationTier::Tier1Primary)
        );
        assert_eq!(resumed.error_code, ActivationErrorCode::None);
    }

    #[test]
    fn focus_epoch_debounce_and_stale_epoch_abort_safely() {
        let mut machine = ActivationMachine::new(ActivationPolicy {
            focus_debounce_ms: 200,
            ..ActivationPolicy::default()
        });
        let e1 = machine.on_focus_change("chrome", false, 1_000);
        let e2 = machine.on_focus_change("notepad", false, 1_010);
        let mut adapter = MockAdapter::new(
            ActivationTier::Tier1Primary,
            vec![(ActivationTier::Tier1Primary, TierResult::Activated)],
        );
        adapter.live_epoch = e2;

        // Stale epoch is rejected immediately.
        let stale = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "chrome",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: e1,
                now_ms: 1_500,
            },
        );
        assert_eq!(stale.error_code, ActivationErrorCode::StaleFocusEpoch);

        // Rapid focus switch within debounce window defers cleanly.
        let debounced = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "notepad",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: e2,
                now_ms: 1_050,
            },
        );
        assert_eq!(debounced.error_code, ActivationErrorCode::TransientBusy);

        // Mid-flight focus change aborts cleanly without reporting Active.
        adapter.reenter = true;
        let mid = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "notepad",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: e2,
                now_ms: 1_300,
            },
        );
        assert_eq!(mid.error_code, ActivationErrorCode::StaleFocusEpoch);
        assert_eq!(mid.state, ActivationState::Cooldown);
    }

    #[test]
    fn app_override_precedence_and_secure_input_guard() {
        let cfg = ActivationConfig {
            auto_activate: true,
            manual_override_cooldown_secs: 30,
            respect_secure_fields: true,
            app_overrides: ActivationConfig::parse_app_overrides(
                "KeePassXC=english, bitwarden = EN, konsole=manual, bad==entry",
            ),
        };
        assert_eq!(cfg.app_overrides.len(), 3);
        let mut machine = ActivationMachine::new(ActivationPolicy::from(&cfg));
        let epoch = machine.on_focus_change("keepassxc.exe", false, 1_000);
        let mut adapter = MockAdapter::new(
            ActivationTier::Tier1Primary,
            vec![(ActivationTier::Tier1Primary, TierResult::Activated)],
        );
        adapter.live_epoch = epoch;

        let blocked_app = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "KeePassXC.exe",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 2_000,
            },
        );
        assert_eq!(
            blocked_app.error_code,
            ActivationErrorCode::AppOverrideEnglish
        );
        assert_eq!(
            machine.can_intercept_keys("keepassxc.exe", false),
            Err(ActivationErrorCode::AppOverrideEnglish)
        );

        let blocked_secure = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "notepad.exe",
                secure_input: true,
                user_initiated: true,
                sandbox_restricted: false,
                focus_epoch: epoch,
                now_ms: 2_000,
            },
        );
        assert_eq!(
            blocked_secure.error_code,
            ActivationErrorCode::SecureInputActive
        );
        assert_eq!(
            machine.can_intercept_keys("notepad.exe", true),
            Err(ActivationErrorCode::SecureInputActive)
        );
    }

    #[test]
    fn capped_exponential_backoff_never_overflows() {
        let machine = ActivationMachine::new(ActivationPolicy {
            base_backoff_ms: 500,
            max_backoff_ms: 300_000,
            ..ActivationPolicy::default()
        });
        assert_eq!(machine.backoff_ms_for_failure(1), 500);
        assert_eq!(machine.backoff_ms_for_failure(2), 1_000);
        assert_eq!(machine.backoff_ms_for_failure(5), 8_000);
        assert_eq!(machine.backoff_ms_for_failure(u32::MAX), 300_000);
    }

    #[test]
    fn sandbox_starts_at_tier3_fallback() {
        let mut machine = ActivationMachine::new(ActivationPolicy {
            focus_debounce_ms: 0,
            ..ActivationPolicy::default()
        });
        let epoch = machine.on_focus_change("org.gnome.TextEditor", false, 100);
        let mut adapter = MockAdapter::new(
            ActivationTier::Tier1Primary,
            vec![(ActivationTier::Tier3Fallback, TierResult::Activated)],
        );
        adapter.live_epoch = epoch;

        let out = machine.evaluate_and_activate(
            &mut adapter,
            ActivationRequest {
                app_id: "org.gnome.TextEditor",
                secure_input: false,
                user_initiated: false,
                sandbox_restricted: true,
                focus_epoch: epoch,
                now_ms: 200,
            },
        );
        assert_eq!(
            out.state,
            ActivationState::Active(ActivationTier::Tier3Fallback)
        );
        assert_eq!(adapter.calls, vec![ActivationTier::Tier3Fallback]);
    }
}

use crate::settings::BotMascotStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BotExpression {
    #[default]
    Normal,
    Blink,
    Happy,
    Wink,
    Sleepy,
    Celebrating,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BotRenderState {
    pub resolved_character: BotMascotStyle,
    pub time_sec: f32,
    pub look_x: f32,
    pub look_y: f32,
    pub audio_energy: f32,
    pub is_happy: bool,
    pub is_waving: bool,
    pub is_music_playing: bool,
    pub is_sleeping: bool,
    pub is_celebrating: bool,
}

pub fn resolve_character(
    configured: BotMascotStyle,
    is_music_playing: bool,
    is_agent_active: bool,
    is_focus_running: bool,
    time_sec: f32,
) -> BotMascotStyle {
    if configured != BotMascotStyle::AutoSquad {
        return configured;
    }
    if is_agent_active {
        return BotMascotStyle::PeachWizard;
    }
    if is_music_playing {
        return BotMascotStyle::LavenderMusic;
    }
    if is_focus_running {
        return BotMascotStyle::ButterGoggles;
    }
    const SQUAD: [BotMascotStyle; 6] = [
        BotMascotStyle::LavenderMusic,
        BotMascotStyle::PeachWizard,
        BotMascotStyle::MintExplorer,
        BotMascotStyle::SkyStarGlasses,
        BotMascotStyle::ButterGoggles,
        BotMascotStyle::LilacBeanie,
    ];
    let idx = ((time_sec / 24.0) as i64).unsigned_abs() as usize % SQUAD.len();
    SQUAD[idx]
}

pub fn compute_expression(state: BotRenderState) -> BotExpression {
    if state.is_celebrating {
        return BotExpression::Celebrating;
    }
    if state.is_sleeping {
        return BotExpression::Sleepy;
    }
    if state.is_happy {
        return match state.resolved_character {
            BotMascotStyle::PeachWizard | BotMascotStyle::SkyStarGlasses => BotExpression::Wink,
            _ => BotExpression::Happy,
        };
    }
    if state.resolved_character == BotMascotStyle::LilacBeanie
        && (state.time_sec * 1.1).sin() > 0.2
    {
        return BotExpression::Happy;
    }
    if state.resolved_character == BotMascotStyle::PeachWizard && (state.time_sec % 4.5) > 3.2 {
        return BotExpression::Wink;
    }
    let cycle = state.time_sec % 3.4;
    if cycle > 3.15 && cycle < 3.31 {
        return BotExpression::Blink;
    }
    BotExpression::Normal
}

/// Companion bot state (5-minute idle sleep, wake wave, celebration, 45-minute wellness reminder).
#[derive(Debug, Clone, Default)]
pub struct BotCompanionState {
    last_tick_ms: Option<i64>,
    celebrate_until_ms: i64,
    wake_wave_until_ms: i64,
    snoozed_until_ms: i64,
    active_seconds_since_break: f64,
    pub is_sleeping: bool,
}

impl BotCompanionState {
    pub const SLEEP_THRESHOLD_SECONDS: f64 = 300.0;
    pub const WELLNESS_INTERVAL_SECONDS: f64 = 2700.0;

    pub fn active_minutes_since_break(&self) -> f64 {
        self.active_seconds_since_break / 60.0
    }

    pub fn is_celebrating(&self, now_ms: i64) -> bool {
        now_ms < self.celebrate_until_ms
    }

    pub fn is_wake_waving(&self, now_ms: i64) -> bool {
        now_ms < self.wake_wave_until_ms
    }

    pub fn trigger_celebration(&mut self, seconds: f64, now_ms: i64) {
        self.is_sleeping = false;
        self.celebrate_until_ms = now_ms + (seconds.clamp(0.5, 10.0) * 1000.0) as i64;
    }

    pub fn acknowledge_break(&mut self, now_ms: i64) {
        self.active_seconds_since_break = 0.0;
        self.snoozed_until_ms = 0;
        self.trigger_celebration(2.6, now_ms);
    }

    pub fn snooze_break(&mut self, minutes: i32, now_ms: i64) {
        self.snoozed_until_ms = now_ms + (minutes.clamp(1, 120) as i64) * 60_000;
    }

    /// Returns `true` when a wellness break reminder is due.
    pub fn update_tick(
        &mut self,
        idle_seconds: f64,
        now_ms: i64,
        living_bot_enabled: bool,
        wellness_enabled: bool,
    ) -> bool {
        let dt = match self.last_tick_ms {
            None => 0.0,
            Some(prev) => ((now_ms - prev) as f64 / 1000.0).clamp(0.0, 5.0),
        };
        self.last_tick_ms = Some(now_ms);

        let sleeping = living_bot_enabled && idle_seconds >= Self::SLEEP_THRESHOLD_SECONDS;
        if self.is_sleeping && !sleeping {
            self.wake_wave_until_ms = now_ms + 1800;
        }
        self.is_sleeping = sleeping;

        if !wellness_enabled || idle_seconds >= Self::SLEEP_THRESHOLD_SECONDS {
            self.active_seconds_since_break = 0.0;
            return false;
        }
        if now_ms < self.snoozed_until_ms {
            return false;
        }
        self.active_seconds_since_break += dt;
        if self.active_seconds_since_break >= Self::WELLNESS_INTERVAL_SECONDS {
            self.active_seconds_since_break = 0.0;
            return true;
        }
        false
    }
}

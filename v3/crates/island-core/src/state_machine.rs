use crate::settings::AppSettings;
use crate::spring::NotchSpring;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IslandSurface {
    #[default]
    Idle,
    HoverPeek,
    MediaPill,
    AgentPill,
    SystemHud,
    DeviceAlert,
    CommandBar,
    NotifExpanded,
    NotifCompact,
    AgentApproval,
    MediaPanel,
    HardwarePanel,
    FocusTimerPanel,
    ShelfPanel,
    CalendarPanel,
    TrayPanel,
    Tucked,
}

impl IslandSurface {
    pub fn is_manual_panel(self) -> bool {
        matches!(
            self,
            Self::MediaPanel
                | Self::HardwarePanel
                | Self::FocusTimerPanel
                | Self::ShelfPanel
                | Self::CalendarPanel
                | Self::TrayPanel
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IslandShape {
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub show_split_pill: bool,
}

impl IslandShape {
    pub const fn new(width: f32, height: f32, radius: f32, show_split_pill: bool) -> Self {
        Self {
            width,
            height,
            radius,
            show_split_pill,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: String,
    pub app_name: String,
    pub primary_app_id: String,
    pub sender: String,
    pub message: String,
    pub timestamp_unix_ms: i64,
    pub is_chat: bool,
    pub accent_hex: String,
    pub chat_id: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudKind {
    Volume,
    Brightness,
    Microphone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudEvent {
    pub kind: HudKind,
    pub value: i32,
    pub is_muted: bool,
    pub label: String,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceAlertKind {
    BluetoothConnected,
    BluetoothDisconnected,
    ChargerConnected,
    ChargerDisconnected,
    BatteryLow,
    BatteryFull,
    WellnessReminder,
    VpnConnected,
    VpnDisconnected,
    SystemGuard,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceAlertEvent {
    pub kind: DeviceAlertKind,
    pub title: String,
    pub subtitle: String,
    pub battery_percent: Option<i32>,
    pub accent_hex: String,
    pub duration_seconds: f64,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessageLine {
    pub text: String,
    pub timestamp_unix_ms: i64,
    pub is_outgoing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadChatEntry {
    pub item: NotificationItem,
    pub unread_count: u32,
    pub history: Vec<ChatMessageLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QueuedNotification {
    item: NotificationItem,
    burst_count: u32,
    last_pushed_ms: i64,
    history: Vec<ChatMessageLine>,
}

const MAX_NOTIF_QUEUE: usize = 20;
const MAX_UNREAD_INBOX: usize = 25;
const MAX_CHAT_HISTORY: usize = 24;
const NOTIF_DEDUPE_WINDOW_MS: i64 = 3_500;

fn seed_chat_history(item: &NotificationItem) -> Vec<ChatMessageLine> {
    let mut out = Vec::new();
    for part in item.message.lines().map(str::trim).filter(|l| !l.is_empty()) {
        out.push(ChatMessageLine {
            text: part.to_string(),
            timestamp_unix_ms: item.timestamp_unix_ms,
            is_outgoing: false,
        });
    }
    if out.len() > MAX_CHAT_HISTORY {
        let excess = out.len() - MAX_CHAT_HISTORY;
        out.drain(0..excess);
    }
    out
}

fn push_chat_history_lines(
    dst: &mut Vec<ChatMessageLine>,
    incoming: &[ChatMessageLine],
    dedupe_last: bool,
) {
    for line in incoming {
        let txt = line.text.trim();
        if txt.is_empty() {
            continue;
        }
        // Optional dedupe against the immediately preceding line (used for replay/reopen paths)
        if dedupe_last {
            let dup = dst
                .last()
                .map(|prev| {
                    prev.is_outgoing == line.is_outgoing
                        && prev.text.eq_ignore_ascii_case(txt)
                        && (prev.timestamp_unix_ms - line.timestamp_unix_ms).abs() <= 1_000
                })
                .unwrap_or(false);
            if dup {
                continue;
            }
        }
        dst.push(ChatMessageLine {
            text: txt.to_string(),
            timestamp_unix_ms: line.timestamp_unix_ms,
            is_outgoing: line.is_outgoing,
        });
    }
    if dst.len() > MAX_CHAT_HISTORY {
        let excess = dst.len() - MAX_CHAT_HISTORY;
        dst.drain(0..excess);
    }
}

fn notif_source_tag(id: &str) -> &'static str {
    if id.starts_with("td_") {
        "td"
    } else if id.starts_with("uia_") {
        "uia"
    } else if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
        "toast"
    } else {
        "other"
    }
}

pub fn same_conversation(a: &NotificationItem, b: &NotificationItem) -> bool {
    if !a.is_chat || !b.is_chat {
        return false;
    }
    if !a.app_name.eq_ignore_ascii_case(&b.app_name) {
        return false;
    }
    if a.chat_id != 0 && b.chat_id != 0 {
        return a.chat_id == b.chat_id;
    }
    let sa = a.sender.trim();
    let sb = b.sender.trim();
    !sa.is_empty() && sa.eq_ignore_ascii_case(sb)
}

fn merge_chat_preview(existing: &str, incoming: &str) -> String {
    let mut lines: Vec<&str> = existing
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for part in incoming.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if lines.last().map(|l| l.eq_ignore_ascii_case(part)).unwrap_or(false) {
            continue;
        }
        lines.push(part);
    }
    if lines.len() > 2 {
        lines = lines[lines.len() - 2..].to_vec();
    }
    lines.join("\n")
}

#[derive(Debug, Clone)]
pub struct DynamicIslandStateMachine {
    notif_entered_ms: i64,
    notif_compact_ms: i64,
    hud_entered_ms: i64,
    device_alert_entered_ms: i64,
    last_interaction_ms: Option<i64>,
    is_tucked: bool,
    is_hovered: bool,
    has_active_media: bool,
    has_active_timer: bool,
    has_active_agent: bool,
    has_pending_approval: bool,
    command_bar_open: bool,
    manual_panel_mode: i32,
    notif_queue: Vec<QueuedNotification>,
    active_notif_idx: usize,
    chat_scroll_offset: usize,
    unread_inbox: Vec<UnreadChatEntry>,
    recent_notif_fingerprints: Vec<(String, String, String, String, i64)>,
    pub current_surface: IslandSurface,
    pub active_notification: Option<NotificationItem>,
    pub active_hud: Option<HudEvent>,
    pub active_device_alert: Option<DeviceAlertEvent>,
    pub last_spring: NotchSpring,
    pub notification_progress: f64,
}

impl Default for DynamicIslandStateMachine {
    fn default() -> Self {
        Self {
            notif_entered_ms: 0,
            notif_compact_ms: 0,
            hud_entered_ms: 0,
            device_alert_entered_ms: 0,
            last_interaction_ms: None,
            is_tucked: false,
            is_hovered: false,
            has_active_media: false,
            has_active_timer: false,
            has_active_agent: false,
            has_pending_approval: false,
            command_bar_open: false,
            manual_panel_mode: 0,
            notif_queue: Vec::new(),
            active_notif_idx: 0,
            chat_scroll_offset: 0,
            unread_inbox: Vec::new(),
            recent_notif_fingerprints: Vec::new(),
            current_surface: IslandSurface::Idle,
            active_notification: None,
            active_hud: None,
            active_device_alert: None,
            last_spring: NotchSpring::Appear,
            notification_progress: 0.0,
        }
    }
}

impl DynamicIslandStateMachine {
    pub fn has_split_activity(&self, settings: &AppSettings) -> bool {
        if !settings.split_live_activity_enabled
            || self.is_tucked
            || self.has_pending_approval
            || self.command_bar_open
            || self.active_device_alert.is_some()
            || self.active_hud.is_some()
            || self.manual_panel_mode != 0
        {
            return false;
        }
        (self.current_surface == IslandSurface::NotifCompact && self.has_active_media)
            || (self.current_surface == IslandSurface::MediaPill
                && (self.has_active_timer || self.has_active_agent))
            || (self.current_surface == IslandSurface::AgentPill && self.has_active_media)
    }

    pub fn set_media_active(&mut self, active: bool) {
        self.has_active_media = active;
        self.recompute_base_surface(None);
    }

    pub fn set_timer_active(&mut self, active: bool) {
        self.has_active_timer = active;
        self.recompute_base_surface(None);
    }

    pub fn set_agent_active(&mut self, active: bool) {
        self.has_active_agent = active;
        self.recompute_base_surface(None);
    }

    pub fn set_approval_pending(&mut self, pending: bool) {
        let ts = self.last_interaction_ms.unwrap_or(self.notif_entered_ms);
        self.set_approval_pending_at(pending, ts);
    }

    pub fn set_approval_pending_at(&mut self, pending: bool, now_ms: i64) {
        if self.has_pending_approval == pending {
            return;
        }
        self.has_pending_approval = pending;
        if pending {
            self.is_tucked = false;
            self.current_surface = IslandSurface::AgentApproval;
            self.last_spring = NotchSpring::Alert;
        } else if !self.notif_queue.is_empty() {
            let idx = self.active_notif_idx.min(self.notif_queue.len() - 1);
            self.activate_queued_notification(idx, now_ms, NotchSpring::Expand);
        } else {
            self.recompute_base_surface(Some(NotchSpring::Dismiss));
        }
    }

    pub fn set_hovered(&mut self, hovered: bool, now_ms: i64) {
        self.is_hovered = hovered;
        if !self.is_tucked {
            self.last_interaction_ms = Some(now_ms);
        }
        if hovered && self.current_surface == IslandSurface::NotifCompact {
            self.expand_notification(now_ms);
        } else {
            self.recompute_base_surface(None);
        }
    }

    pub fn untuck(&mut self, now_ms: i64) {
        if !self.has_pending_approval {
            self.is_tucked = false;
            self.last_interaction_ms = Some(now_ms);
            self.recompute_base_surface(Some(NotchSpring::Appear));
        }
    }

    fn archive_to_unread_inbox(
        &mut self,
        item: NotificationItem,
        count: u32,
        history: Vec<ChatMessageLine>,
    ) {
        if !item.is_chat {
            return;
        }
        let add = count.max(1);
        let incoming_hist = if history.is_empty() {
            seed_chat_history(&item)
        } else {
            history
        };
        if let Some(pos) = self
            .unread_inbox
            .iter()
            .position(|u| same_conversation(&u.item, &item))
        {
            let mut existing = self.unread_inbox.remove(pos);
            existing.item.id = item.id;
            existing.item.timestamp_unix_ms = item.timestamp_unix_ms;
            if item.chat_id != 0 && existing.item.chat_id == 0 {
                existing.item.chat_id = item.chat_id;
            }
            existing.item.message = merge_chat_preview(&existing.item.message, &item.message);
            push_chat_history_lines(&mut existing.history, &incoming_hist, true);
            existing.unread_count = existing.unread_count.saturating_add(add);
            self.unread_inbox.insert(0, existing);
        } else {
            self.unread_inbox.insert(
                0,
                UnreadChatEntry {
                    item,
                    unread_count: add,
                    history: incoming_hist,
                },
            );
            if self.unread_inbox.len() > MAX_UNREAD_INBOX {
                self.unread_inbox.truncate(MAX_UNREAD_INBOX);
            }
        }
    }

    fn archive_pending_queue_to_inbox(&mut self) {
        let drained: Vec<QueuedNotification> = self.notif_queue.drain(..).collect();
        self.active_notif_idx = 0;
        self.chat_scroll_offset = 0;
        self.active_notification = None;
        for q in drained {
            self.archive_to_unread_inbox(q.item, q.burst_count, q.history);
        }
    }

    pub fn unread_inbox(&self) -> &[UnreadChatEntry] {
        &self.unread_inbox
    }

    pub fn unread_chat_count(&self) -> u32 {
        self.unread_inbox
            .iter()
            .map(|e| e.unread_count)
            .fold(0u32, |acc, v| acc.saturating_add(v))
    }

    pub fn unread_conversation_count(&self) -> usize {
        self.unread_inbox.len()
    }

    pub fn mark_conversation_read(&mut self, item: &NotificationItem) {
        self.unread_inbox
            .retain(|u| !same_conversation(&u.item, item));
    }

    /// Silently sync an existing unread chat (e.g. TDLib startup `updateNewChat`) into `unread_inbox`
    /// without interrupting the user with a live banner pop-up. Returns `true` if `unread_inbox` changed.
    pub fn sync_unread_chat(&mut self, item: NotificationItem, unread_count: u32) -> bool {
        if !item.is_chat || item.message.trim().is_empty() {
            return false;
        }
        let count = unread_count.max(1);
        // Already being shown in the live notification queue -> backfill chat_id (including active_notification), do not duplicate
        if let Some(q) = self
            .notif_queue
            .iter_mut()
            .find(|q| same_conversation(&q.item, &item))
        {
            let mut changed = false;
            if item.chat_id != 0 && q.item.chat_id == 0 {
                q.item.chat_id = item.chat_id;
                changed = true;
            }
            if let Some(active) = &mut self.active_notification {
                if same_conversation(active, &item) && item.chat_id != 0 && active.chat_id == 0 {
                    active.chat_id = item.chat_id;
                    changed = true;
                }
            }
            return changed;
        }

        let incoming_hist = seed_chat_history(&item);
        if let Some(pos) = self
            .unread_inbox
            .iter()
            .position(|u| same_conversation(&u.item, &item))
        {
            let existing = &mut self.unread_inbox[pos];
            let mut changed = false;
            if item.chat_id != 0 && existing.item.chat_id == 0 {
                existing.item.chat_id = item.chat_id;
                changed = true;
            }
            if existing.item.sender.eq_ignore_ascii_case("Telegram")
                && !item.sender.trim().is_empty()
                && !item.sender.eq_ignore_ascii_case("Telegram")
            {
                existing.item.sender = item.sender.clone();
                changed = true;
            }
            if existing.unread_count != count {
                existing.unread_count = count;
                changed = true;
            }
            if item.timestamp_unix_ms >= existing.item.timestamp_unix_ms
                && (existing.item.message != item.message || existing.item.id != item.id)
            {
                existing.item.id = item.id;
                existing.item.timestamp_unix_ms = item.timestamp_unix_ms;
                existing.item.message = item.message;
                push_chat_history_lines(&mut existing.history, &incoming_hist, true);
                changed = true;
            }
            if changed {
                self.unread_inbox
                    .sort_by(|a, b| b.item.timestamp_unix_ms.cmp(&a.item.timestamp_unix_ms));
            }
            return changed;
        }

        self.unread_inbox.push(UnreadChatEntry {
            item,
            unread_count: count,
            history: incoming_hist,
        });
        self.unread_inbox
            .sort_by(|a, b| b.item.timestamp_unix_ms.cmp(&a.item.timestamp_unix_ms));
        if self.unread_inbox.len() > MAX_UNREAD_INBOX {
            self.unread_inbox.truncate(MAX_UNREAD_INBOX);
        }
        true
    }

    /// Clear a chat from BOTH `unread_inbox` and active `notif_queue` when marked read externally
    /// (e.g. TDLib `updateChatReadInbox` or chat muted). Prevents already-read queued chats from
    /// resurrecting into `unread_inbox` on timeout.
    pub fn mark_chat_id_read(&mut self, chat_id: i64, now_ms: i64) -> bool {
        if chat_id == 0 {
            return false;
        }
        let before_inbox = self.unread_inbox.len();
        self.unread_inbox.retain(|u| u.item.chat_id != chat_id);
        let mut changed = self.unread_inbox.len() != before_inbox;

        if let Some(q_pos) = self
            .notif_queue
            .iter()
            .position(|q| q.item.chat_id == chat_id)
        {
            changed = true;
            self.notif_queue.remove(q_pos);
            if self.notif_queue.is_empty() {
                self.active_notif_idx = 0;
                self.chat_scroll_offset = 0;
                self.active_notification = None;
                self.notification_progress = 0.0;
                if matches!(
                    self.current_surface,
                    IslandSurface::NotifExpanded | IslandSurface::NotifCompact
                ) {
                    self.recompute_base_surface(Some(NotchSpring::Dismiss));
                }
            } else if q_pos < self.active_notif_idx {
                self.active_notif_idx = self.active_notif_idx.saturating_sub(1);
            } else if q_pos == self.active_notif_idx {
                let next_idx = self.active_notif_idx.min(self.notif_queue.len() - 1);
                if !self.has_pending_approval
                    && matches!(
                        self.current_surface,
                        IslandSurface::NotifExpanded | IslandSurface::NotifCompact
                    )
                {
                    self.activate_queued_notification(next_idx, now_ms, NotchSpring::Collapse);
                } else {
                    self.active_notif_idx = next_idx;
                    self.active_notification =
                        self.notif_queue.get(next_idx).map(|q| q.item.clone());
                }
            }
        }
        changed
    }

    pub fn mark_all_read(&mut self) {
        self.unread_inbox.clear();
    }

    /// Remove a single unread conversation by index from `unread_inbox` (and from `notif_queue` if queued),
    /// returning the removed `NotificationItem` so callers can also prune matching history entries.
    pub fn remove_unread_at(&mut self, idx: usize, now_ms: i64) -> Option<NotificationItem> {
        if idx >= self.unread_inbox.len() {
            return None;
        }
        let removed = self.unread_inbox.remove(idx).item;
        if removed.chat_id != 0 {
            let _ = self.mark_chat_id_read(removed.chat_id, now_ms);
        } else if let Some(q_pos) = self
            .notif_queue
            .iter()
            .position(|q| same_conversation(&q.item, &removed))
        {
            self.notif_queue.remove(q_pos);
            if self.notif_queue.is_empty() {
                self.active_notif_idx = 0;
                self.chat_scroll_offset = 0;
                self.active_notification = None;
                self.notification_progress = 0.0;
            } else if q_pos < self.active_notif_idx {
                self.active_notif_idx = self.active_notif_idx.saturating_sub(1);
            } else if q_pos == self.active_notif_idx {
                self.active_notif_idx = self.active_notif_idx.min(self.notif_queue.len() - 1);
                self.active_notification = self
                    .notif_queue
                    .get(self.active_notif_idx)
                    .map(|q| q.item.clone());
            }
        }
        Some(removed)
    }

    /// Re-open up to `MAX_NOTIF_QUEUE` unread chats from the persistent inbox into the live Notch queue.
    /// Any live queued chats are preserved in the inbox first, and overflow beyond `MAX_NOTIF_QUEUE`
    /// remains safely in `unread_inbox`.
    pub fn open_unread_inbox_queue(&mut self, now_ms: i64) -> bool {
        if self.has_pending_approval {
            return false;
        }
        if !self.notif_queue.is_empty() {
            self.archive_pending_queue_to_inbox();
        }
        if self.unread_inbox.is_empty() {
            return false;
        }
        let take_n = self.unread_inbox.len().min(MAX_NOTIF_QUEUE);
        let entries: Vec<UnreadChatEntry> = self.unread_inbox.drain(..take_n).collect();
        for entry in entries {
            let hist = if entry.history.is_empty() {
                seed_chat_history(&entry.item)
            } else {
                entry.history
            };
            self.notif_queue.push(QueuedNotification {
                item: entry.item,
                burst_count: entry.unread_count.max(1),
                last_pushed_ms: now_ms,
                history: hist,
            });
        }
        self.activate_queued_notification(0, now_ms, NotchSpring::Expand);
        true
    }

    pub fn tuck(&mut self) {
        if !self.has_pending_approval {
            self.manual_panel_mode = 0;
            self.command_bar_open = false;
            self.archive_pending_queue_to_inbox();
            self.active_device_alert = None;
            self.active_hud = None;
            self.is_tucked = true;
            self.current_surface = IslandSurface::Tucked;
            self.last_spring = NotchSpring::Dismiss;
        }
    }

    pub fn toggle_tuck(&mut self, now_ms: i64) {
        if !self.has_pending_approval {
            if self.is_tucked {
                self.untuck(now_ms);
            } else {
                self.tuck();
            }
        }
    }

    pub fn cycle_panel_mode(&mut self, delta: i32, now_ms: i64) {
        if !self.has_pending_approval {
            self.is_tucked = false;
            self.last_interaction_ms = Some(now_ms);
            self.archive_pending_queue_to_inbox();
            self.manual_panel_mode = (self.manual_panel_mode + delta + 7).rem_euclid(7);
            self.recompute_base_surface(Some(if delta > 0 {
                NotchSpring::Expand
            } else {
                NotchSpring::Collapse
            }));
        }
    }

    pub fn open_panel(&mut self, mode: i32, now_ms: i64) {
        if !self.has_pending_approval {
            self.is_tucked = false;
            self.command_bar_open = false;
            self.last_interaction_ms = Some(now_ms);
            self.active_device_alert = None;
            self.active_hud = None;
            self.archive_pending_queue_to_inbox();
            self.manual_panel_mode = mode.clamp(0, 6);
            self.recompute_base_surface(Some(if mode != 0 {
                NotchSpring::Expand
            } else {
                NotchSpring::Collapse
            }));
        }
    }

    pub fn open_command_bar(&mut self, now_ms: i64) {
        if !self.has_pending_approval {
            self.is_tucked = false;
            self.manual_panel_mode = 0;
            self.last_interaction_ms = Some(now_ms);
            self.active_device_alert = None;
            self.active_hud = None;
            self.archive_pending_queue_to_inbox();
            self.command_bar_open = true;
            self.current_surface = IslandSurface::CommandBar;
            self.last_spring = NotchSpring::Expand;
        }
    }

    pub fn close_command_bar(&mut self, now_ms: i64) {
        if self.command_bar_open {
            self.command_bar_open = false;
            self.last_interaction_ms = Some(now_ms);
            self.recompute_base_surface(Some(NotchSpring::Collapse));
        }
    }

    pub fn push_device_alert(&mut self, alert: DeviceAlertEvent, now_ms: i64) -> bool {
        if !self.has_pending_approval
            && !self.command_bar_open
            && !(self.active_notification.is_some()
                && self.current_surface == IslandSurface::NotifExpanded)
        {
            self.is_tucked = false;
            self.active_hud = None;
            self.active_device_alert = Some(alert);
            self.device_alert_entered_ms = now_ms;
            self.current_surface = IslandSurface::DeviceAlert;
            self.last_spring = NotchSpring::Alert;
            true
        } else {
            false
        }
    }

    pub fn dismiss_device_alert(&mut self, now_ms: i64) {
        if self.active_device_alert.is_some() {
            self.active_device_alert = None;
            self.last_interaction_ms = Some(now_ms);
            self.recompute_base_surface(Some(NotchSpring::Collapse));
        }
    }

    pub fn push_hud(&mut self, hud: HudEvent, now_ms: i64) {
        if !self.has_pending_approval
            && !self.command_bar_open
            && self.manual_panel_mode <= 0
            && self.active_device_alert.is_none()
            && !(self.active_notification.is_some()
                && self.current_surface == IslandSurface::NotifExpanded)
        {
            self.is_tucked = false;
            self.active_hud = Some(hud);
            self.hud_entered_ms = now_ms;
            self.current_surface = IslandSurface::SystemHud;
            self.last_spring = NotchSpring::Expand;
        }
    }

    pub fn notif_queue_len(&self) -> usize {
        self.notif_queue.len()
    }

    /// 1-based position of the currently displayed notification in the unread queue (0 if empty).
    pub fn notif_queue_pos(&self) -> usize {
        if self.notif_queue.is_empty() {
            0
        } else {
            self.active_notif_idx.min(self.notif_queue.len() - 1) + 1
        }
    }

    /// Number of consecutive messages merged into the currently active notification.
    pub fn active_notif_burst_count(&self) -> u32 {
        self.notif_queue
            .get(self.active_notif_idx)
            .map(|q| q.burst_count)
            .unwrap_or(0)
    }

    /// Full chronological chat message history for the currently active notification (oldest -> newest).
    pub fn active_chat_history(&self) -> &[ChatMessageLine] {
        self.notif_queue
            .get(self.active_notif_idx)
            .map(|q| q.history.as_slice())
            .unwrap_or(&[])
    }

    /// Lines scrolled upward from the newest message (`0` = pinned to bottom/latest).
    pub fn chat_scroll_offset(&self) -> usize {
        self.chat_scroll_offset
    }

    /// Scroll the active chat history up (`delta_lines > 0` = older messages) or down (`< 0` = newer).
    pub fn scroll_active_chat(&mut self, delta_lines: i32, now_ms: i64) -> bool {
        let total = self.active_chat_history().len();
        if total <= 1 {
            self.chat_scroll_offset = 0;
            return false;
        }
        let max_scroll = total.saturating_sub(1);
        let prev = self.chat_scroll_offset;
        if delta_lines > 0 {
            self.chat_scroll_offset = prev.saturating_add(delta_lines as usize).min(max_scroll);
        } else if delta_lines < 0 {
            self.chat_scroll_offset = prev.saturating_sub(delta_lines.unsigned_abs() as usize);
        }
        self.notif_entered_ms = now_ms;
        self.notification_progress = 1.0;
        self.last_interaction_ms = Some(now_ms);
        self.chat_scroll_offset != prev
    }

    /// Append the user's own sent reply directly into the active Notch chat thread so they can
    /// continue chatting seamlessly inside the Notch without opening Telegram.
    pub fn append_outgoing_reply(&mut self, text: String, now_ms: i64) -> bool {
        let clean = text.trim();
        if clean.is_empty() {
            return false;
        }
        let Some(entry) = self.notif_queue.get_mut(self.active_notif_idx) else {
            return false;
        };
        let line = ChatMessageLine {
            text: clean.to_string(),
            timestamp_unix_ms: now_ms,
            is_outgoing: true,
        };
        push_chat_history_lines(&mut entry.history, &[line], false);
        entry.last_pushed_ms = now_ms;
        self.active_notification = Some(entry.item.clone());
        self.chat_scroll_offset = 0;
        self.notif_entered_ms = now_ms;
        self.notif_compact_ms = now_ms;
        self.notification_progress = 1.0;
        self.last_interaction_ms = Some(now_ms);
        self.current_surface = IslandSurface::NotifExpanded;
        true
    }

    /// Replace the last optimistic outgoing reply bubble with a visible failure notice inside
    /// `NotifExpanded` when TDLib asynchronously rejects a `sendMessage` request.
    /// Returns `true` if shown inline inside an open Telegram chat thread, `false` otherwise.
    pub fn mark_last_outgoing_reply_failed(&mut self, error_msg: &str, now_ms: i64) -> bool {
        if self.current_surface != IslandSurface::NotifExpanded {
            return false;
        }
        let Some(entry) = self.notif_queue.get_mut(self.active_notif_idx) else {
            return false;
        };
        if !entry.item.app_name.eq_ignore_ascii_case("Telegram") {
            return false;
        }
        let reason = error_msg.trim();
        let notice = if reason.is_empty() {
            "⚠ Gagal kirim (teks disalin ke clipboard)".to_string()
        } else {
            format!("⚠ Gagal kirim: {} (disalin)", reason)
        };
        if let Some(last) = entry.history.last_mut() {
            if last.is_outgoing {
                last.is_outgoing = false;
                last.text = notice;
                last.timestamp_unix_ms = now_ms;
            } else {
                push_chat_history_lines(
                    &mut entry.history,
                    &[ChatMessageLine {
                        text: notice,
                        timestamp_unix_ms: now_ms,
                        is_outgoing: false,
                    }],
                    false,
                );
            }
        }
        self.chat_scroll_offset = 0;
        self.notif_entered_ms = now_ms;
        self.notification_progress = 1.0;
        true
    }

    fn activate_queued_notification(&mut self, idx: usize, now_ms: i64, spring: NotchSpring) {
        let Some(entry) = self.notif_queue.get(idx) else {
            return;
        };
        self.is_tucked = false;
        self.command_bar_open = false;
        self.active_device_alert = None;
        self.active_hud = None;
        self.manual_panel_mode = 0;
        self.active_notif_idx = idx;
        self.chat_scroll_offset = 0;
        self.active_notification = Some(entry.item.clone());
        self.notif_entered_ms = now_ms;
        self.notif_compact_ms = now_ms;
        self.notification_progress = 1.0;
        self.current_surface = IslandSurface::NotifExpanded;
        self.last_spring = spring;
    }

    /// Enqueue or merge an incoming notification without overwriting active unread chats.
    /// Returns `true` when accepted (new or merged), `false` when suppressed as a recent duplicate.
    pub fn push_notification(&mut self, item: NotificationItem, now_ms: i64) -> bool {
        self.push_notification_inner(item, now_ms, false, 1, Vec::new())
    }

    /// Explicit user replay (e.g., clicking a Tray History / Inbox item or Test button):
    /// bypasses recent fingerprint dedupe, preserves conversation uniqueness, full history & unread count,
    /// and brings the notification to focus immediately.
    pub fn reopen_notification(&mut self, item: NotificationItem, now_ms: i64) {
        if let Some(existing_idx) = self
            .notif_queue
            .iter()
            .position(|q| same_conversation(&q.item, &item))
        {
            let incoming_hist = seed_chat_history(&item);
            let entry = &mut self.notif_queue[existing_idx];
            entry.item.id = item.id;
            entry.item.timestamp_unix_ms = item.timestamp_unix_ms;
            if item.chat_id != 0 && entry.item.chat_id == 0 {
                entry.item.chat_id = item.chat_id;
            }
            entry.item.message = item.message;
            if entry.history.is_empty() {
                push_chat_history_lines(&mut entry.history, &incoming_hist, true);
            }
            entry.last_pushed_ms = now_ms;
            if !self.has_pending_approval {
                self.activate_queued_notification(existing_idx, now_ms, NotchSpring::Alert);
            }
            return;
        }

        // Preserve any accumulated unread_count & full chat history if reopening from unread_inbox
        let mut preserved_count = 1u32;
        let mut preserved_hist = Vec::new();
        let mut item = item;
        if item.is_chat {
            if let Some(pos) = self
                .unread_inbox
                .iter()
                .position(|u| same_conversation(&u.item, &item))
            {
                let old = self.unread_inbox.remove(pos);
                if item.chat_id == 0 && old.item.chat_id != 0 {
                    item.chat_id = old.item.chat_id;
                }
                preserved_count = old.unread_count.max(1);
                preserved_hist = old.history;
            }
        }

        let _ = self.push_notification_inner(item, now_ms, true, preserved_count, preserved_hist);
        if !self.has_pending_approval && !self.notif_queue.is_empty() {
            let idx = self.notif_queue.len() - 1;
            self.activate_queued_notification(idx, now_ms, NotchSpring::Alert);
        }
    }

    fn push_notification_inner(
        &mut self,
        item: NotificationItem,
        now_ms: i64,
        bypass_dedupe: bool,
        preserved_burst: u32,
        preserved_history: Vec<ChatMessageLine>,
    ) -> bool {
        self.recent_notif_fingerprints
            .retain(|(_, _, _, _, ts)| (now_ms - *ts).abs() <= 5_000);

        let app_low = item.app_name.trim().to_ascii_lowercase();
        let sender_low = item.sender.trim().to_ascii_lowercase();
        let msg_low = item.message.trim().to_ascii_lowercase();
        let incoming_src = notif_source_tag(&item.id);

        if !bypass_dedupe {
            let is_dup = self
                .recent_notif_fingerprints
                .iter()
                .any(|(fp_id, app, sender, msg, ts)| {
                    if !item.id.is_empty() && fp_id == &item.id {
                        return true;
                    }
                    if app == &app_low
                        && sender == &sender_low
                        && msg == &msg_low
                        && (now_ms - *ts).abs() <= NOTIF_DEDUPE_WINDOW_MS
                    {
                        let fp_src = notif_source_tag(fp_id);
                        // Suppress cross-source duplicates (e.g., TDLib + Windows Toast) or ID-less items,
                        // while allowing distinct authoritative IDs from the same source (e.g., two "[Foto]" in 1s).
                        return item.id.is_empty() || fp_id.is_empty() || fp_src != incoming_src;
                    }
                    false
                });
            if is_dup {
                // Backfill authoritative TDLib chat_id if a Toast/UIA duplicate arrived first with chat_id == 0
                if item.chat_id != 0 {
                    for q in &mut self.notif_queue {
                        if same_conversation(&q.item, &item) && q.item.chat_id == 0 {
                            q.item.chat_id = item.chat_id;
                        }
                    }
                    if let Some(active) = &mut self.active_notification {
                        if same_conversation(active, &item) && active.chat_id == 0 {
                            active.chat_id = item.chat_id;
                        }
                    }
                    for u in &mut self.unread_inbox {
                        if same_conversation(&u.item, &item) && u.item.chat_id == 0 {
                            u.item.chat_id = item.chat_id;
                        }
                    }
                }
                return false;
            }
        }

        self.recent_notif_fingerprints
            .push((item.id.clone(), app_low, sender_low, msg_low, now_ms));
        if self.recent_notif_fingerprints.len() > 32 {
            let overflow = self.recent_notif_fingerprints.len() - 32;
            self.recent_notif_fingerprints.drain(0..overflow);
        }

        // Merge consecutive messages from the same chat conversation cleanly instead of duplicating/dropping
        if !bypass_dedupe {
            if let Some(existing_idx) = self
                .notif_queue
                .iter()
                .position(|q| same_conversation(&q.item, &item))
            {
                {
                    let incoming_hist = seed_chat_history(&item);
                    let entry = &mut self.notif_queue[existing_idx];
                    entry.item.id = item.id;
                    entry.item.timestamp_unix_ms = item.timestamp_unix_ms;
                    if item.chat_id != 0 && entry.item.chat_id == 0 {
                        entry.item.chat_id = item.chat_id;
                    }
                    entry.item.message = merge_chat_preview(&entry.item.message, &item.message);
                    push_chat_history_lines(&mut entry.history, &incoming_hist, false);
                    entry.burst_count = entry.burst_count.saturating_add(1);
                    entry.last_pushed_ms = now_ms;
                }
                if !self.has_pending_approval {
                    if existing_idx == self.active_notif_idx && self.active_notification.is_some() {
                        self.active_notification =
                            Some(self.notif_queue[existing_idx].item.clone());
                        // Snap to newest message when a fresh message arrives in the active chat
                        self.chat_scroll_offset = 0;
                        self.notif_entered_ms = now_ms;
                        self.notif_compact_ms = now_ms;
                        self.notification_progress = 1.0;
                        if self.current_surface == IslandSurface::NotifCompact {
                            self.current_surface = IslandSurface::NotifExpanded;
                            self.last_spring = NotchSpring::Alert;
                        }
                    } else if self.active_notification.is_none()
                        || (self.current_surface == IslandSurface::NotifCompact && !self.is_hovered)
                    {
                        self.activate_queued_notification(existing_idx, now_ms, NotchSpring::Alert);
                    }
                }
                return true;
            }
        }

        // If an already-compacted unhovered notification is replaced by a brand-new incoming chat,
        // archive the completed compact chat into the persistent unread inbox instead of dropping it.
        if !self.has_pending_approval
            && self.current_surface == IslandSurface::NotifCompact
            && !self.is_hovered
            && self.notif_queue.len() == 1
        {
            self.archive_pending_queue_to_inbox();
        }

        // If this conversation already has unread messages sitting in the persistent inbox,
        // pull them forward and merge so the total unread count & full history stay continuous.
        let mut initial_burst = preserved_burst.max(1);
        let mut item = item;
        let mut hist = preserved_history;
        let incoming_hist = seed_chat_history(&item);
        let mut same_as_inbox_msg = false;
        if !bypass_dedupe && item.is_chat {
            if let Some(pos) = self
                .unread_inbox
                .iter()
                .position(|u| same_conversation(&u.item, &item))
            {
                let old = self.unread_inbox.remove(pos);
                if item.chat_id == 0 && old.item.chat_id != 0 {
                    item.chat_id = old.item.chat_id;
                }
                same_as_inbox_msg = !item.id.is_empty() && old.item.id == item.id;
                if same_as_inbox_msg {
                    hist = old.history;
                    initial_burst = old.unread_count.max(1);
                } else {
                    item.message = merge_chat_preview(&old.item.message, &item.message);
                    hist = old.history;
                    initial_burst = old.unread_count.saturating_add(1);
                }
            }
        }
        if (!bypass_dedupe && !same_as_inbox_msg) || hist.is_empty() {
            push_chat_history_lines(&mut hist, &incoming_hist, false);
        }

        // Distinct notification: append to queue so earlier chats are NEVER overwritten
        self.notif_queue.push(QueuedNotification {
            item,
            burst_count: initial_burst,
            last_pushed_ms: now_ms,
            history: hist,
        });
        if self.notif_queue.len() > MAX_NOTIF_QUEUE {
            let evict_idx = if self.active_notif_idx == 0 { 1 } else { 0 };
            let evicted = self.notif_queue.remove(evict_idx);
            self.archive_to_unread_inbox(evicted.item, evicted.burst_count, evicted.history);
            if evict_idx < self.active_notif_idx {
                self.active_notif_idx = self.active_notif_idx.saturating_sub(1);
            }
        }

        if self.has_pending_approval {
            return true;
        }

        let new_idx = self.notif_queue.len() - 1;
        if self.active_notification.is_none()
            || (self.current_surface == IslandSurface::NotifCompact && !self.is_hovered)
        {
            self.activate_queued_notification(new_idx, now_ms, NotchSpring::Alert);
        }
        true
    }

    pub fn prev_notification(&mut self, now_ms: i64) -> bool {
        if self.has_pending_approval || self.notif_queue.len() <= 1 {
            return false;
        }
        let len = self.notif_queue.len();
        let next_idx = if self.active_notif_idx == 0 {
            len - 1
        } else {
            self.active_notif_idx - 1
        };
        self.activate_queued_notification(next_idx, now_ms, NotchSpring::Expand);
        true
    }

    pub fn next_notification(&mut self, now_ms: i64) -> bool {
        if self.has_pending_approval || self.notif_queue.len() <= 1 {
            return false;
        }
        let next_idx = (self.active_notif_idx + 1) % self.notif_queue.len();
        self.activate_queued_notification(next_idx, now_ms, NotchSpring::Expand);
        true
    }

    pub fn expand_notification(&mut self, now_ms: i64) {
        if self.active_notification.is_some() && !self.has_pending_approval {
            self.notif_entered_ms = now_ms;
            self.notification_progress = 1.0;
            self.current_surface = IslandSurface::NotifExpanded;
            self.last_spring = NotchSpring::Expand;
        }
    }

    fn finish_active_notification(&mut self, now_ms: i64, archive_as_unread: bool) {
        if !self.notif_queue.is_empty() {
            let remove_idx = self.active_notif_idx.min(self.notif_queue.len() - 1);
            let removed = self.notif_queue.remove(remove_idx);
            if archive_as_unread {
                self.archive_to_unread_inbox(removed.item, removed.burst_count, removed.history);
            } else {
                self.mark_conversation_read(&removed.item);
            }
        }
        if !self.notif_queue.is_empty() && !self.has_pending_approval {
            let next_idx = self.active_notif_idx.min(self.notif_queue.len() - 1);
            self.activate_queued_notification(next_idx, now_ms, NotchSpring::Expand);
        } else {
            self.active_notif_idx = 0;
            self.active_notification = None;
            self.notification_progress = 0.0;
            self.recompute_base_surface(Some(NotchSpring::Dismiss));
        }
    }

    pub fn dismiss_notification_at(&mut self, now_ms: i64) {
        self.finish_active_notification(now_ms, false);
    }

    pub fn dismiss_notification(&mut self) {
        let now_ms = self.notif_entered_ms;
        self.dismiss_notification_at(now_ms);
    }

    pub fn dismiss_all_notifications(&mut self) {
        let removed: Vec<QueuedNotification> = self.notif_queue.drain(..).collect();
        for q in removed {
            self.mark_conversation_read(&q.item);
        }
        self.active_notif_idx = 0;
        self.active_notification = None;
        self.notification_progress = 0.0;
        self.recompute_base_surface(Some(NotchSpring::Dismiss));
    }

    pub fn tick(&mut self, now_ms: i64, settings: &AppSettings, is_typing_reply: bool) {
        if self.has_pending_approval {
            return;
        }
        if let Some(alert) = &self.active_device_alert {
            if self.current_surface == IslandSurface::DeviceAlert {
                if self.is_hovered {
                    self.device_alert_entered_ms = now_ms;
                } else if (now_ms - self.device_alert_entered_ms) as f64 / 1000.0
                    >= alert.duration_seconds
                {
                    self.active_device_alert = None;
                    self.last_interaction_ms = Some(now_ms);
                    self.recompute_base_surface(Some(NotchSpring::Collapse));
                }
                return;
            }
        }
        if self.active_hud.is_some() && self.current_surface == IslandSurface::SystemHud {
            if (now_ms - self.hud_entered_ms) as f64 / 1000.0 >= 1.8 {
                self.active_hud = None;
                self.last_interaction_ms = Some(now_ms);
                self.recompute_base_surface(Some(NotchSpring::Collapse));
            }
            return;
        }
        if self.active_notification.is_some() {
            if self.is_hovered || is_typing_reply {
                if self.current_surface == IslandSurface::NotifExpanded {
                    self.notif_entered_ms = now_ms;
                    self.notification_progress = 1.0;
                } else if self.current_surface == IslandSurface::NotifCompact {
                    self.notif_compact_ms = now_ms;
                    self.notification_progress = 1.0;
                }
            } else if self.current_surface == IslandSurface::NotifExpanded {
                let expand_secs = settings.notif_expand_seconds.max(0.5);
                let elapsed = (now_ms - self.notif_entered_ms) as f64 / 1000.0;
                self.notification_progress = (1.0 - elapsed / expand_secs).clamp(0.0, 1.0);
                if elapsed >= expand_secs {
                    if self.notif_queue.len() > 1 {
                        // Advance cleanly to the next queued chat AND preserve expired chat in unread inbox!
                        self.last_interaction_ms = Some(now_ms);
                        self.finish_active_notification(now_ms, true);
                    } else if settings.iphone_notif_compact_phase {
                        self.current_surface = IslandSurface::NotifCompact;
                        self.notif_compact_ms = now_ms;
                        self.notification_progress = 1.0;
                        self.last_spring = NotchSpring::Collapse;
                    } else {
                        self.last_interaction_ms = Some(now_ms);
                        self.finish_active_notification(now_ms, true);
                    }
                }
            } else if self.current_surface == IslandSurface::NotifCompact {
                let compact_secs = settings.notif_compact_seconds.max(0.5);
                let elapsed = (now_ms - self.notif_compact_ms) as f64 / 1000.0;
                self.notification_progress = (1.0 - elapsed / compact_secs).clamp(0.0, 1.0);
                if elapsed >= compact_secs {
                    self.last_interaction_ms = Some(now_ms);
                    self.finish_active_notification(now_ms, true);
                }
            } else {
                // Defensive recovery if surface ever drifted while active_notification remained Some
                self.current_surface = IslandSurface::NotifCompact;
                self.notif_compact_ms = now_ms;
                self.notification_progress = 1.0;
                self.last_spring = NotchSpring::Appear;
            }
            return;
        }
        if self.command_bar_open || self.is_hovered || is_typing_reply {
            if !self.is_tucked {
                self.last_interaction_ms = Some(now_ms);
            }
            return;
        }
        if settings.notch_auto_hide && !self.is_tucked {
            let timeout = if self.manual_panel_mode > 0 { 8.0 } else { 3.8 };
            match self.last_interaction_ms {
                None => self.last_interaction_ms = Some(now_ms),
                Some(last) => {
                    if (now_ms - last) as f64 / 1000.0 >= timeout {
                        self.manual_panel_mode = 0;
                        self.is_tucked = true;
                        self.current_surface = IslandSurface::Tucked;
                        self.last_spring = NotchSpring::Dismiss;
                    }
                }
            }
        }
    }

    /// macOS Sequoia / real Dynamic Island surface dimensions (in DIP).
    pub fn compute_shape(&self, settings: &AppSettings) -> IslandShape {
        let palette = settings.palette();
        let split = self.has_split_activity(settings);
        match self.current_surface {
            IslandSurface::Tucked => IslandShape::new(76.0, 3.0, 1.5, false),
            IslandSurface::SystemHud => IslandShape::new(240.0, 40.0, 20.0, false),
            IslandSurface::DeviceAlert => {
                let is_wellness = matches!(
                    self.active_device_alert.as_ref().map(|a| a.kind),
                    Some(DeviceAlertKind::WellnessReminder)
                );
                if is_wellness {
                    IslandShape::new(412.0, 84.0, palette.card_radius, false)
                } else {
                    IslandShape::new(320.0, 48.0, 24.0, false)
                }
            }
            IslandSurface::CommandBar => IslandShape::new(480.0, 242.0, palette.card_radius, false),
            IslandSurface::AgentApproval => {
                IslandShape::new(468.0, 188.0, palette.card_radius, false)
            }
            IslandSurface::NotifExpanded => {
                let is_chat = self
                    .active_notification
                    .as_ref()
                    .map(|n| n.is_chat)
                    .unwrap_or(false);
                if is_chat {
                    let msg_count = self.active_chat_history().len();
                    let h = match msg_count {
                        0 | 1 => 176.0,
                        2 => 214.0,
                        _ => 256.0,
                    };
                    IslandShape::new(440.0, h, palette.card_radius, false)
                } else {
                    IslandShape::new(440.0, 96.0, palette.card_radius, false)
                }
            }
            IslandSurface::NotifCompact => IslandShape::new(300.0, 34.0, 17.0, split),
            IslandSurface::MediaPanel => IslandShape::new(440.0, 208.0, palette.card_radius, false),
            IslandSurface::HardwarePanel => {
                IslandShape::new(476.0, 354.0, palette.card_radius, false)
            }
            IslandSurface::FocusTimerPanel => {
                IslandShape::new(440.0, 198.0, palette.card_radius, false)
            }
            IslandSurface::ShelfPanel => IslandShape::new(472.0, 268.0, palette.card_radius, false),
            IslandSurface::CalendarPanel => {
                IslandShape::new(468.0, 274.0, palette.card_radius, false)
            }
            IslandSurface::TrayPanel => IslandShape::new(468.0, 232.0, palette.card_radius, false),
            IslandSurface::AgentPill => IslandShape::new(308.0, 34.0, 17.0, split),
            IslandSurface::MediaPill => IslandShape::new(300.0, 34.0, 17.0, split),
            IslandSurface::HoverPeek => {
                if settings.bot_only_idle {
                    IslandShape::new(126.0, 38.0, 19.0, false)
                } else {
                    IslandShape::new(260.0, 40.0, 20.0, false)
                }
            }
            IslandSurface::Idle => {
                if settings.bot_only_idle {
                    IslandShape::new(72.0, 34.0, 17.0, false)
                } else {
                    IslandShape::new(196.0, 34.0, 17.0, false)
                }
            }
        }
    }

    fn recompute_base_surface(&mut self, spring: Option<NotchSpring>) {
        if self.has_pending_approval {
            self.current_surface = IslandSurface::AgentApproval;
        } else if self.command_bar_open {
            self.current_surface = IslandSurface::CommandBar;
        } else if self.active_device_alert.is_some() {
            self.current_surface = IslandSurface::DeviceAlert;
        } else if self.active_hud.is_some() {
            self.current_surface = IslandSurface::SystemHud;
        } else if self.is_tucked {
            self.current_surface = IslandSurface::Tucked;
        } else if self.active_notification.is_some() {
            if !matches!(
                self.current_surface,
                IslandSurface::NotifExpanded | IslandSurface::NotifCompact
            ) {
                self.current_surface = IslandSurface::NotifCompact;
                if let Some(ts) = self.last_interaction_ms {
                    self.notif_compact_ms = ts;
                }
                self.notification_progress = 1.0;
                self.last_spring = spring.unwrap_or(NotchSpring::Appear);
            }
        } else {
            if self.manual_panel_mode > 0 {
                self.current_surface = match self.manual_panel_mode {
                    1 => IslandSurface::MediaPanel,
                    2 => IslandSurface::HardwarePanel,
                    3 => IslandSurface::FocusTimerPanel,
                    4 => IslandSurface::ShelfPanel,
                    5 => IslandSurface::CalendarPanel,
                    _ => IslandSurface::TrayPanel,
                };
                self.last_spring = spring.unwrap_or(NotchSpring::Expand);
            } else if self.has_active_agent {
                self.current_surface = IslandSurface::AgentPill;
                self.last_spring = spring.unwrap_or(NotchSpring::Appear);
            } else if self.has_active_media {
                self.current_surface = IslandSurface::MediaPill;
                self.last_spring = spring.unwrap_or(NotchSpring::Appear);
            } else {
                self.current_surface = if self.is_hovered {
                    IslandSurface::HoverPeek
                } else {
                    IslandSurface::Idle
                };
                self.last_spring = spring.unwrap_or(if self.is_hovered {
                    NotchSpring::Expand
                } else {
                    NotchSpring::Collapse
                });
            }
        }
    }
}

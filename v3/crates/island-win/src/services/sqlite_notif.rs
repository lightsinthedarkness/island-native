use crate::system::{now_unix_ms, to_wide};
use island_core::parsers::parse_toast_xml;
use island_core::state_machine::NotificationItem;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type Sqlite3OpenV2 =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type Sqlite3CloseV2 = unsafe extern "C" fn(*mut c_void) -> c_int;
type Sqlite3PrepareV2 = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    c_int,
    *mut *mut c_void,
    *mut *const c_char,
) -> c_int;
type Sqlite3BindInt64 = unsafe extern "C" fn(*mut c_void, c_int, i64) -> c_int;
type Sqlite3Step = unsafe extern "C" fn(*mut c_void) -> c_int;
type Sqlite3ColumnInt64 = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
type Sqlite3ColumnText = unsafe extern "C" fn(*mut c_void, c_int) -> *const u8;
type Sqlite3Finalize = unsafe extern "C" fn(*mut c_void) -> c_int;
type Sqlite3BusyTimeout = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
const SQLITE_OPEN_URI: c_int = 0x0000_0040;

struct WinSqliteApi {
    _hmod: HMODULE,
    open_v2: Sqlite3OpenV2,
    close_v2: Sqlite3CloseV2,
    prepare_v2: Sqlite3PrepareV2,
    bind_int64: Sqlite3BindInt64,
    step: Sqlite3Step,
    col_int64: Sqlite3ColumnInt64,
    col_text: Sqlite3ColumnText,
    finalize: Sqlite3Finalize,
    busy_timeout: Sqlite3BusyTimeout,
}

unsafe impl Send for WinSqliteApi {}

impl WinSqliteApi {
    fn load() -> Option<Self> {
        unsafe {
            let name = to_wide("winsqlite3.dll");
            let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
            macro_rules! sym {
                ($fn_name:literal, $ty:ty) => {{
                    let p = GetProcAddress(hmod, PCSTR(concat!($fn_name, "\0").as_ptr()))?;
                    std::mem::transmute::<_, $ty>(p)
                }};
            }
            Some(Self {
                _hmod: hmod,
                open_v2: sym!("sqlite3_open_v2", Sqlite3OpenV2),
                close_v2: sym!("sqlite3_close_v2", Sqlite3CloseV2),
                prepare_v2: sym!("sqlite3_prepare_v2", Sqlite3PrepareV2),
                bind_int64: sym!("sqlite3_bind_int64", Sqlite3BindInt64),
                step: sym!("sqlite3_step", Sqlite3Step),
                col_int64: sym!("sqlite3_column_int64", Sqlite3ColumnInt64),
                col_text: sym!("sqlite3_column_text", Sqlite3ColumnText),
                finalize: sym!("sqlite3_finalize", Sqlite3Finalize),
                busy_timeout: sym!("sqlite3_busy_timeout", Sqlite3BusyTimeout),
            })
        }
    }
}

/// Universal Windows Notification watcher reading `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db`
/// via Windows built-in `winsqlite3.dll` (zero external SQLite C compilation, closes handle after each poll for 0 KB cache!).
pub struct UniversalNotifWatcher {
    api: Option<WinSqliteApi>,
    db_path: PathBuf,
    initialized: bool,
    last_arrival: i64,
    last_id: i64,
    pub history: Vec<NotificationItem>,
}

impl UniversalNotifWatcher {
    pub fn new() -> Self {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let db_path = PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications")
            .join("wpndatabase.db");
        Self {
            api: WinSqliteApi::load(),
            db_path,
            initialized: false,
            last_arrival: 0,
            last_id: 0,
            history: Vec::new(),
        }
    }

    pub fn record_history(&mut self, mut item: NotificationItem) {
        let sender_trimmed = item.sender.trim();
        if !sender_trimmed.is_empty() {
            if item.chat_id == 0 {
                if let Some(prev) = self.history.iter().find(|x| {
                    x.chat_id != 0
                        && x.app_name.trim().eq_ignore_ascii_case(item.app_name.trim())
                        && x.sender.trim().eq_ignore_ascii_case(sender_trimmed)
                }) {
                    item.chat_id = prev.chat_id;
                }
            } else {
                // Backfill authoritative TDLib chat_id onto existing Toast history rows for the same sender
                for prev in &mut self.history {
                    if prev.chat_id == 0
                        && prev.app_name.trim().eq_ignore_ascii_case(item.app_name.trim())
                        && prev.sender.trim().eq_ignore_ascii_case(sender_trimmed)
                    {
                        prev.chat_id = item.chat_id;
                    }
                }
            }
        }
        self.history.retain(|x| {
            !(x.id == item.id
                || (x.app_name.trim().eq_ignore_ascii_case(item.app_name.trim())
                    && x.sender.trim().eq_ignore_ascii_case(item.sender.trim())
                    && x.message.trim().eq_ignore_ascii_case(item.message.trim())
                    && (x.timestamp_unix_ms - item.timestamp_unix_ms).abs() <= 5_000))
        });
        self.history.insert(0, item);
        self.history
            .sort_by(|a, b| b.timestamp_unix_ms.cmp(&a.timestamp_unix_ms));
        if self.history.len() > 40 {
            self.history.truncate(40);
        }
    }

    /// Remove a single notification (or all history entries from the same chat conversation)
    /// without resetting the SQLite high-water mark so dismissed items never reappear on future polls.
    pub fn remove_history_item(&mut self, target: &NotificationItem) {
        self.history.retain(|x| {
            if x.id == target.id {
                return false;
            }
            if target.is_chat
                && x.is_chat
                && island_core::state_machine::same_conversation(x, target)
            {
                return false;
            }
            true
        });
    }

    /// Clear all cached notification history while keeping the SQLite high-water mark intact.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Poll `wpndatabase.db` once and return newly arrived notifications (from ALL Windows apps).
    pub fn poll_once(&mut self) -> Vec<NotificationItem> {
        let Some(api) = &self.api else {
            return Vec::new();
        };
        if !self.db_path.is_file() {
            return Vec::new();
        }
        // Build read-only URI so SQLite opens cleanly without taking a write lock on Windows WPN service.
        let uri_path = self.db_path.to_string_lossy().replace('\\', "/");
        let uri = format!("file:/{}?mode=ro", uri_path.trim_start_matches('/'));
        let Ok(c_uri) = CString::new(uri) else {
            return Vec::new();
        };

        unsafe {
            let mut db: *mut c_void = std::ptr::null_mut();
            let rc = (api.open_v2)(
                c_uri.as_ptr(),
                &mut db,
                SQLITE_OPEN_READONLY | SQLITE_OPEN_URI,
                std::ptr::null(),
            );
            if rc != SQLITE_OK || db.is_null() {
                if !db.is_null() {
                    (api.close_v2)(db);
                }
                return Vec::new();
            }
            (api.busy_timeout)(db, 400);

            let mut arrived = Vec::new();
            let mut initial_recent = Vec::new();
            if !self.initialized {
                // Capture high-water mark
                if let Some((max_arr, max_id)) = Self::query_max_watermark(api, db) {
                    self.last_arrival = max_arr;
                    self.last_id = max_id;
                }
                // Populate initial history (last 15 toasts) without firing live banners
                initial_recent = Self::query_recent(api, db);
                self.initialized = true;
            } else {
                let rows = Self::query_since(api, db, self.last_arrival, self.last_id);
                for (id, arrival, primary_id, payload) in rows {
                    if arrival > self.last_arrival
                        || (arrival == self.last_arrival && id > self.last_id)
                    {
                        self.last_arrival = arrival;
                        self.last_id = id;
                    }
                    let ts_ms = filetime_to_unix_ms(arrival).unwrap_or_else(now_unix_ms);
                    if let Some(item) =
                        parse_toast_xml(&id.to_string(), &primary_id, &payload, ts_ms)
                    {
                        arrived.push(item);
                    }
                }
            }

            (api.close_v2)(db);

            for item in initial_recent.into_iter().rev() {
                self.record_history(item);
            }
            for item in &arrived {
                self.record_history(item.clone());
            }
            arrived
        }
    }

    unsafe fn query_max_watermark(api: &WinSqliteApi, db: *mut c_void) -> Option<(i64, i64)> {
        let sql = CString::new(
            "SELECT ArrivalTime, Id FROM Notification WHERE Type='toast' ORDER BY ArrivalTime DESC, Id DESC LIMIT 1",
        )
        .ok()?;
        let mut stmt: *mut c_void = std::ptr::null_mut();
        if (api.prepare_v2)(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) != SQLITE_OK
            || stmt.is_null()
        {
            return None;
        }
        let mut out = Some((0, 0));
        if (api.step)(stmt) == SQLITE_ROW {
            out = Some(((api.col_int64)(stmt, 0), (api.col_int64)(stmt, 1)));
        }
        (api.finalize)(stmt);
        out
    }

    unsafe fn query_recent(api: &WinSqliteApi, db: *mut c_void) -> Vec<NotificationItem> {
        let Ok(sql) = CString::new(
            "SELECT n.Id, n.ArrivalTime, h.PrimaryId, CAST(n.Payload AS TEXT) \
             FROM Notification n \
             LEFT JOIN NotificationHandler h ON h.RecordId = n.HandlerId \
             WHERE n.Type = 'toast' \
             ORDER BY n.ArrivalTime DESC, n.Id DESC LIMIT 15",
        ) else {
            return Vec::new();
        };
        let mut stmt: *mut c_void = std::ptr::null_mut();
        if (api.prepare_v2)(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) != SQLITE_OK
            || stmt.is_null()
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        while (api.step)(stmt) == SQLITE_ROW {
            let id = (api.col_int64)(stmt, 0);
            let arr = (api.col_int64)(stmt, 1);
            let pid = col_to_string(api, stmt, 2);
            let xml = col_to_string(api, stmt, 3);
            let ts = filetime_to_unix_ms(arr).unwrap_or_else(now_unix_ms);
            if let Some(item) = parse_toast_xml(&id.to_string(), &pid, &xml, ts) {
                out.push(item);
            }
        }
        (api.finalize)(stmt);
        out
    }

    unsafe fn query_since(
        api: &WinSqliteApi,
        db: *mut c_void,
        last_arr: i64,
        last_id: i64,
    ) -> Vec<(i64, i64, String, String)> {
        let Ok(sql) = CString::new(
            "SELECT n.Id, n.ArrivalTime, h.PrimaryId, CAST(n.Payload AS TEXT) \
             FROM Notification n \
             LEFT JOIN NotificationHandler h ON h.RecordId = n.HandlerId \
             WHERE n.Type = 'toast' \
               AND (n.ArrivalTime > ?1 OR (n.ArrivalTime = ?1 AND n.Id > ?2)) \
             ORDER BY n.ArrivalTime ASC, n.Id ASC LIMIT 20",
        ) else {
            return Vec::new();
        };
        let mut stmt: *mut c_void = std::ptr::null_mut();
        if (api.prepare_v2)(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) != SQLITE_OK
            || stmt.is_null()
        {
            return Vec::new();
        }
        (api.bind_int64)(stmt, 1, last_arr);
        (api.bind_int64)(stmt, 2, last_id);
        let mut out = Vec::new();
        while (api.step)(stmt) == SQLITE_ROW {
            let id = (api.col_int64)(stmt, 0);
            let arr = (api.col_int64)(stmt, 1);
            let pid = col_to_string(api, stmt, 2);
            let xml = col_to_string(api, stmt, 3);
            out.push((id, arr, pid, xml));
        }
        (api.finalize)(stmt);
        out
    }
}

unsafe fn col_to_string(api: &WinSqliteApi, stmt: *mut c_void, col: c_int) -> String {
    let ptr = (api.col_text)(stmt, col);
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr as *const c_char)
            .to_string_lossy()
            .into_owned()
    }
}

/// Convert Windows FILETIME (100ns ticks since 1601-01-01) to Unix epoch milliseconds.
fn filetime_to_unix_ms(ft: i64) -> Option<i64> {
    const EPOCH_DIFF_100NS: i64 = 116_444_736_000_000_000;
    if ft > EPOCH_DIFF_100NS {
        Some((ft - EPOCH_DIFF_100NS) / 10_000)
    } else {
        None
    }
}

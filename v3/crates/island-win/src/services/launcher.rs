use crate::system::to_wide;
use island_core::parsers::{is_packaged_path, parse_package_family_name};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HGLOBAL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{
    CoCreateInstance, CLSCTX_INPROC_SERVER, STATFLAG_NONAME, STREAM_SEEK_SET,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{ExtractIconExW, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumChildWindows, EnumWindows, GetClassNameW, GetForegroundWindow, GetIconInfo,
    GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GW_OWNER, HICON, ICONINFO,
    SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone)]
pub struct DockAppItem {
    pub title: String,
    pub exe_path: String,
    pub hwnd: isize,
    pub is_running: bool,
    pub is_pinned: bool,
    pub is_foreground: bool,
}

/// Resolve Windows Store / MSIX AUMID from `AppxManifest.xml` beside a `WindowsApps` exe.
pub fn resolve_packaged_aumid(exe_path: &str) -> Option<String> {
    let path = Path::new(exe_path);
    let dir = path.parent()?;
    let dir_name = dir.file_name()?.to_str()?;
    let family = parse_package_family_name(dir_name)?;
    let exe_name = path.file_name()?.to_str()?;
    let manifest = dir.join("AppxManifest.xml");
    let mut app_id = "App".to_string();

    if let Ok(xml) = std::fs::read_to_string(&manifest) {
        let mut cursor = xml.as_str();
        let mut first_id: Option<String> = None;
        while let Some(pos) = cursor.find("<Application") {
            let rest = &cursor[pos..];
            let end = rest.find('>').unwrap_or(rest.len());
            let tag = &rest[..end];
            let id = extract_xml_attr(tag, "Id");
            let ex = extract_xml_attr(tag, "Executable");
            if first_id.is_none() {
                first_id = id.clone();
            }
            if let (Some(ex_val), Some(id_val)) = (ex, id) {
                let ex_file = Path::new(&ex_val)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&ex_val);
                if ex_file.eq_ignore_ascii_case(exe_name) {
                    app_id = id_val;
                    first_id = None;
                    break;
                }
            }
            cursor = &rest[end..];
        }
        if let Some(id) = first_id {
            app_id = id;
        }
    }
    Some(format!("{}!{}", family, app_id))
}

fn extract_xml_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{}=\"", attr);
    let start = tag.find(&needle)? + needle.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    let val = rest[..end].trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

/// Launch an executable, packaged `WindowsApps` AUMID, file, or shell URI cleanly.
pub fn launch_app(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() {
        return false;
    }
    if is_packaged_path(t) {
        if let Some(aumid) = resolve_packaged_aumid(t) {
            return open_shell_uri(&format!("shell:AppsFolder\\{}", aumid));
        }
    }
    open_shell_uri(t)
}

pub fn open_shell_uri(uri: &str) -> bool {
    let u = uri.trim();
    if u.is_empty() {
        return false;
    }
    unsafe {
        let op = to_wide("open");
        let file = to_wide(u);
        let h = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (h.0 as isize) > 32
    }
}

pub fn launch_with_args(exe_path: &str, args: &str) -> bool {
    unsafe {
        let op = to_wide("open");
        let file = to_wide(exe_path);
        let params = to_wide(args);
        let h = ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (h.0 as isize) > 32
    }
}

/// Focus a running window matching `app_name` / `primary_app_id`, or launch it via `shell:AppsFolder\<AUMID>`.
/// Used by Universal Notification Quick Reply (for non-Telegram apps after copying reply text to clipboard).
pub fn focus_or_launch_notification_app(app_name: &str, primary_app_id: &str) -> bool {
    let running = enumerate_visible_windows();
    let needle_app = app_name.to_ascii_lowercase();
    let needle_id = primary_app_id.to_ascii_lowercase();

    for (hwnd, title, exe) in &running {
        let exe_l = exe.to_ascii_lowercase();
        let title_l = title.to_ascii_lowercase();
        if (!needle_app.is_empty()
            && (exe_l.contains(&needle_app) || title_l.contains(&needle_app)))
            || (!needle_id.is_empty() && needle_id.contains("whatsapp") && exe_l.contains("whatsapp"))
            || (!needle_id.is_empty() && needle_id.contains("discord") && exe_l.contains("discord"))
            || (!needle_id.is_empty() && needle_id.contains("slack") && exe_l.contains("slack"))
            || (!needle_id.is_empty() && needle_id.contains("teams") && exe_l.contains("teams"))
        {
            focus_hwnd(HWND(*hwnd as *mut c_void));
            return true;
        }
    }

    if !primary_app_id.trim().is_empty() && primary_app_id.contains('!') {
        return open_shell_uri(&format!("shell:AppsFolder\\{}", primary_app_id.trim()));
    }
    false
}

pub fn focus_hwnd(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn focus_or_launch_dock_app(app: &DockAppItem) {
    if app.is_running && app.hwnd != 0 {
        let hwnd = HWND(app.hwnd as *mut c_void);
        unsafe {
            if GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                return;
            }
        }
        focus_hwnd(hwnd);
    } else {
        launch_app(&app.exe_path);
    }
}

/// Query full executable path for a process ID (returns empty string if access denied).
pub fn query_process_exe_path(pid: u32) -> String {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }
}

const SKIP_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "Open With Dummy Window Class For Interim Dialog",
];

const SKIP_EXES: &[&str] = &[
    "islandnative",
    "islandnativev3",
    "islandnativetg",
    "applicationframehost",
    "openwith",
    "textinputhost",
    "searchhost",
    "startmenuexperiencehost",
];

/// For Windows Store / UWP `ApplicationFrameWindow` hosts, locate the real child `CoreWindow` process PID.
unsafe fn resolve_uwp_child_pid(frame_hwnd: HWND, host_pid: u32) -> u32 {
    struct Ctx {
        host_pid: u32,
        found_pid: u32,
    }
    unsafe extern "system" fn child_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        let mut cpid = 0u32;
        GetWindowThreadProcessId(child, Some(&mut cpid));
        if cpid != 0 && cpid != ctx.host_pid {
            ctx.found_pid = cpid;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = Ctx {
        host_pid,
        found_pid: 0,
    };
    let _ = EnumChildWindows(frame_hwnd, Some(child_cb), LPARAM(&mut ctx as *mut _ as isize));
    ctx.found_pid
}

/// Enumerate all visible top-level application windows `(hwnd, title, exe_path)`.
pub fn enumerate_visible_windows() -> Vec<(isize, String, String)> {
    let mut results: Vec<(isize, String, String)> = Vec::new();
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        // Skip cloaked UWP/virtual-desktop windows and non-app tool windows
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let is_app_win = (ex & WS_EX_APPWINDOW.0) != 0;
        // Per Windows Taskbar rules, WS_EX_TOOLWINDOW always excludes a window
        if (ex & WS_EX_TOOLWINDOW.0) != 0 {
            return BOOL(1);
        }
        if (ex & WS_EX_NOACTIVATE.0) != 0 && !is_app_win {
            return BOOL(1);
        }
        // Follow Windows Taskbar eligibility: skip owned child/dialog windows unless explicitly WS_EX_APPWINDOW
        if !is_app_win {
            if let Ok(owner) = GetWindow(hwnd, GW_OWNER) {
                if !owner.0.is_null() {
                    return BOOL(1);
                }
            }
        }
        let mut title_buf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, &mut title_buf);
        if tlen <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title_buf[..tlen as usize])
            .trim()
            .to_string();
        if title.is_empty() || title.eq_ignore_ascii_case("Pick an app") {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 128];
        let clen = GetClassNameW(hwnd, &mut cls_buf);
        let cls = String::from_utf16_lossy(&cls_buf[..clen.max(0) as usize]);
        if SKIP_CLASSES.iter().any(|&s| s.eq_ignore_ascii_case(&cls)) {
            return BOOL(1);
        }
        if !IsIconic(hwnd).as_bool() {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok()
                && (rc.right - rc.left <= 0 || rc.bottom - rc.top <= 0)
            {
                return BOOL(1);
            }
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        let is_uwp_frame = cls.eq_ignore_ascii_case("ApplicationFrameWindow");
        if is_uwp_frame {
            let child_pid = resolve_uwp_child_pid(hwnd, pid);
            if child_pid != 0 {
                pid = child_pid;
            }
        }
        let exe = query_process_exe_path(pid);
        if exe.is_empty() {
            return BOOL(1);
        }
        let stem = Path::new(&exe)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // Keep minimized/suspended UWP Store apps (whose child CoreWindow detached -> ApplicationFrameHost)
        // visible in the Dock so users can restore them when replace_taskbar is active!
        let keep_minimized_uwp = is_uwp_frame && stem == "applicationframehost" && IsIconic(hwnd).as_bool();
        if !keep_minimized_uwp && SKIP_EXES.iter().any(|&s| s == stem) {
            return BOOL(1);
        }
        let list = &mut *(lparam.0 as *mut Vec<(isize, String, String)>);
        list.push((hwnd.0 as isize, title, exe));
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut results as *mut _ as isize));
    }
    results
}

/// Build Dock app snapshot containing ONLY currently running visible application windows
/// (excludes unlaunched pinned apps, background helpers, owned dialogs, and hidden windows).
pub fn snapshot_running_dock_apps() -> Vec<DockAppItem> {
    snapshot_dock_apps(&[])
}

/// Build Dock app snapshot merging pinned executables and running windows.
pub fn snapshot_dock_apps(pinned_exes: &[String]) -> Vec<DockAppItem> {
    let fg = unsafe { GetForegroundWindow().0 as isize };
    let running = enumerate_visible_windows();
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for pin in pinned_exes {
        let p = pin.trim();
        if p.is_empty() {
            continue;
        }
        seen.insert(p.to_ascii_lowercase());
        if let Some((hwnd, title, _)) = running.iter().find(|(_, _, e)| e.eq_ignore_ascii_case(p)) {
            out.push(DockAppItem {
                title: title.clone(),
                exe_path: p.to_string(),
                hwnd: *hwnd,
                is_running: true,
                is_pinned: true,
                is_foreground: *hwnd == fg,
            });
        } else {
            let name = Path::new(p)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("App")
                .to_string();
            out.push(DockAppItem {
                title: name,
                exe_path: p.to_string(),
                hwnd: 0,
                is_running: false,
                is_pinned: true,
                is_foreground: false,
            });
        }
    }

    for (hwnd, title, exe) in running {
        let exe_low = exe.to_ascii_lowercase();
        let dedup_key = if exe_low.ends_with("applicationframehost.exe") {
            format!("{}::{}", exe_low, title.to_ascii_lowercase())
        } else {
            exe_low
        };
        if seen.insert(dedup_key) {
            out.push(DockAppItem {
                title,
                exe_path: exe,
                hwnd,
                is_running: true,
                is_pinned: false,
                is_foreground: hwnd == fg,
            });
        } else if hwnd == fg {
            // Prefer the active foreground window when an app has multiple open windows (e.g. topmost + normal)
            if let Some(existing) = out
                .iter_mut()
                .find(|a| a.exe_path.eq_ignore_ascii_case(&exe) && !a.is_foreground)
            {
                existing.hwnd = hwnd;
                existing.title = title;
                existing.is_foreground = true;
            }
        }
    }
    out
}

/// Extract the primary 32×32 icon from an executable and encode it to PNG bytes via WIC.
pub fn extract_exe_icon_png(exe_path: &str) -> Option<Vec<u8>> {
    let mut target = exe_path.to_string();
    if let Some(fname) = Path::new(exe_path).file_name().and_then(|s| s.to_str()) {
        if fname.eq_ignore_ascii_case("eguiProxy.exe") {
            if let Some(dir) = Path::new(exe_path).parent() {
                let alt = dir.join("egui.exe");
                if alt.is_file() {
                    target = alt.to_string_lossy().into_owned();
                }
            }
        }
    }
    if !Path::new(&target).is_file() {
        return None;
    }

    unsafe {
        let wpath = to_wide(&target);
        let mut hicon = HICON::default();
        let count = ExtractIconExW(PCWSTR(wpath.as_ptr()), 0, Some(&mut hicon), None, 1);
        if count == 0 || hicon.is_invalid() {
            return None;
        }
        let png = hicon_to_png_bytes(hicon);
        let _ = DestroyIcon(hicon);
        png
    }
}

unsafe fn hicon_to_png_bytes(hicon: HICON) -> Option<Vec<u8>> {
    let mut ii = ICONINFO::default();
    if GetIconInfo(hicon, &mut ii).is_err() {
        return None;
    }
    let mut bm = BITMAP::default();
    let (w, h) = if !ii.hbmColor.is_invalid()
        && GetObjectW(
            ii.hbmColor,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut c_void),
        ) > 0
        && bm.bmWidth > 0
        && bm.bmHeight > 0
    {
        ((bm.bmWidth as u32).clamp(16, 128), (bm.bmHeight as u32).clamp(16, 128))
    } else {
        (32u32, 32u32)
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let hdc = CreateCompatibleDC(None);
    let mut ok = false;
    if !hdc.is_invalid() {
        if !ii.hbmColor.is_invalid() {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = GetDIBits(
                hdc,
                ii.hbmColor,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bi,
                DIB_RGB_COLORS,
            );
            ok = lines > 0;
        }
        let _ = DeleteDC(hdc);
    }
    if !ii.hbmColor.is_invalid() {
        let _ = DeleteObject(ii.hbmColor);
    }
    if !ii.hbmMask.is_invalid() {
        let _ = DeleteObject(ii.hbmMask);
    }
    if !ok {
        return None;
    }
    // Check if alpha channel is all-zero (legacy 24-bit icon without alpha); if so, make non-black opaque.
    let any_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
    if !any_alpha {
        for p in pixels.chunks_exact_mut(4) {
            if p[0] != 0 || p[1] != 0 || p[2] != 0 {
                p[3] = 255;
            }
        }
    }

    // Encode BGRA pixels to PNG in memory via WIC
    let wic: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
    let encoder = wic
        .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
        .ok()?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
    let mut frame = None;
    encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
    let frame = frame?;
    frame.Initialize(None).ok()?;
    frame.SetSize(w, h).ok()?;
    let mut fmt = GUID_WICPixelFormat32bppBGRA;
    frame.SetPixelFormat(&mut fmt).ok()?;
    frame.WritePixels(h, w * 4, &pixels).ok()?;
    frame.Commit().ok()?;
    encoder.Commit().ok()?;

    let mut stat = Default::default();
    stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
    let size = stat.cbSize as usize;
    if size == 0 || size > 256 * 1024 {
        return None;
    }
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let mut out = vec![0u8; size];
    let mut read = 0u32;
    let _ = stream.Read(out.as_mut_ptr() as *mut c_void, size as u32, Some(&mut read));
    out.truncate(read as usize);
    Some(out)
}

// =========================================================================
// HKCU Startup Manager
// =========================================================================

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "IslandNative";

pub fn is_startup_enabled() -> bool {
    unsafe {
        let k = to_wide(RUN_KEY);
        let v = to_wide(RUN_VALUE);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let mut ty = REG_VALUE_TYPE::default();
        let mut sz = 0u32;
        let ok = RegQueryValueExW(hkey, PCWSTR(v.as_ptr()), None, Some(&mut ty), None, Some(&mut sz))
            .is_ok()
            && sz > 2;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_startup_enabled(enable: bool, exe_path: &str) -> bool {
    unsafe {
        let k = to_wide(RUN_KEY);
        let v = to_wide(RUN_VALUE);
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(k.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_err()
        {
            return false;
        }
        let ok = if enable {
            let cmd = format!("\"{}\"", exe_path);
            let wcmd = to_wide(&cmd);
            let bytes = std::slice::from_raw_parts(wcmd.as_ptr() as *const u8, wcmd.len() * 2);
            RegSetValueExW(hkey, PCWSTR(v.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok()
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(v.as_ptr()));
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

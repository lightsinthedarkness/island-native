//! Strict Named Pipe SDDL DACL builder and per-client caller token/SID/integrity verification.

use std::ffi::c_void;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_SUCCESS, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, RevertToSelf,
    TokenIntegrityLevel, TokenUser, PSECURITY_DESCRIPTOR, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, ImpersonateNamedPipeClient};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};

pub const SVC_REG_KEY: &str = r"SOFTWARE\IslandNative\Service";
pub const SVC_AUTHORIZED_SID_VAL: &str = "AuthorizedSid";
const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x0000_2000;

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Validate strict SID format (`S-1-5-21-a-b-c-d` with `u32` sub-authorities, or `S-1-5-18`).
pub fn is_valid_authorized_sid(sid: &str) -> bool {
    let s = sid.trim();
    if s == "S-1-5-18" {
        return true;
    }
    let Some(rest) = s.strip_prefix("S-1-5-21-") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u32>().is_ok())
}

/// Canonical strict SDDL DACL + SACL:
/// - Protected DACL (`D:P`)
/// - DENY ACEs FIRST: Network (`NU`) and Anonymous (`AN`) denied full access
/// - SYSTEM (`SY`) and Administrators (`BA`): full control (`GA`)
/// - Authorized user SID: explicit mask `0x0012019b` (read/write/attrs/sync — NO `FILE_CREATE_PIPE_INSTANCE` `0x0004`!)
/// - Mandatory label: Medium (`S:(ML;;NW;;;ME)`)
pub fn build_pipe_sddl(authorized_sid: &str) -> Result<String, &'static str> {
    let sid = authorized_sid.trim();
    if !is_valid_authorized_sid(sid) {
        return Err("invalid_authorized_sid");
    }
    Ok(format!(
        "D:P(D;;GA;;;NU)(D;;GA;;;AN)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x0012019b;;;{sid})S:(ML;;NW;;;ME)"
    ))
}

pub fn create_security_descriptor_from_sddl(sddl: &str) -> Result<PSECURITY_DESCRIPTOR, String> {
    let wsddl = to_wide(sddl);
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let mut sd_size = 0u32;
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(wsddl.as_ptr()),
            SDDL_REVISION_1,
            &mut sd,
            Some(&mut sd_size),
        )
        .map_err(|e| format!("ConvertStringSecurityDescriptorToSecurityDescriptorW failed: {e}"))?;
    }
    Ok(sd)
}

pub fn free_security_descriptor(sd: PSECURITY_DESCRIPTOR) {
    if !sd.0.is_null() {
        unsafe {
            let _ = LocalFree(HLOCAL(sd.0));
        }
    }
}

pub fn read_authorized_sid_from_hklm() -> Option<String> {
    unsafe {
        let mut hkey = HKEY::default();
        let wsub = to_wide(SVC_REG_KEY);
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(wsub.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let wname = to_wide(SVC_AUTHORIZED_SID_VAL);
        let mut ty = REG_VALUE_TYPE(0);
        let mut len = 0u32;
        if RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut ty),
            None,
            Some(&mut len),
        ) != ERROR_SUCCESS
            || ty != REG_SZ
            || len == 0
            || len > 512
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        ) == ERROR_SUCCESS;
        let _ = RegCloseKey(hkey);
        if !ok || ty != REG_SZ || (len as usize) > buf.len() {
            return None;
        }
        let words: Vec<u16> = buf[..(len as usize / 2) * 2]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
        let sid = String::from_utf16_lossy(&words[..end]).trim().to_string();
        if is_valid_authorized_sid(&sid) {
            Some(sid)
        } else {
            None
        }
    }
}

struct RevertGuard;

impl Drop for RevertGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = RevertToSelf();
        }
    }
}

/// Verify connecting pipe client matches `authorized_sid` (or SYSTEM) and runs at >= Medium integrity.
/// Must be called after reading at least 1 byte from the pipe on Windows.
pub fn verify_pipe_client(pipe: HANDLE, authorized_sid: &str) -> Result<u32, &'static str> {
    let mut client_pid = 0u32;
    unsafe {
        GetNamedPipeClientProcessId(pipe, &mut client_pid)
            .map_err(|_| "client_pid_lookup_failed")?;
        if client_pid <= 4 {
            return Err("invalid_client_pid");
        }
        ImpersonateNamedPipeClient(pipe).map_err(|_| "impersonate_failed")?;
    }
    let _revert = RevertGuard;

    unsafe {
        let mut token = HANDLE::default();
        OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &mut token)
            .map_err(|_| "open_thread_token_failed")?;

        let user_res = (|| -> Result<String, &'static str> {
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            if len == 0 || len > 4096 {
                return Err("token_user_len_invalid");
            }
            let mut words = vec![0u64; (len as usize).div_ceil(8)];
            let cap = (words.len() * 8) as u32;
            GetTokenInformation(
                token,
                TokenUser,
                Some(words.as_mut_ptr() as *mut c_void),
                cap,
                &mut len,
            )
            .map_err(|_| "token_user_query_failed")?;
            if (len as usize) < std::mem::size_of::<TOKEN_USER>() {
                return Err("token_user_short");
            }
            let tu = &*(words.as_ptr() as *const TOKEN_USER);
            let mut sid_str = PWSTR::null();
            ConvertSidToStringSidW(tu.User.Sid, &mut sid_str)
                .map_err(|_| "sid_convert_failed")?;
            if sid_str.is_null() {
                return Err("sid_convert_null");
            }
            let s = sid_str.to_string().unwrap_or_default();
            let _ = LocalFree(HLOCAL(sid_str.0 as *mut c_void));
            Ok(s)
        })();

        let integrity_ok = (|| -> bool {
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut len);
            if len == 0 || len > 1024 {
                return false;
            }
            let mut words = vec![0u64; (len as usize).div_ceil(8)];
            let cap = (words.len() * 8) as u32;
            if GetTokenInformation(
                token,
                TokenIntegrityLevel,
                Some(words.as_mut_ptr() as *mut c_void),
                cap,
                &mut len,
            )
            .is_err()
                || (len as usize) < std::mem::size_of::<TOKEN_MANDATORY_LABEL>()
            {
                return false;
            }
            let tml = &*(words.as_ptr() as *const TOKEN_MANDATORY_LABEL);
            let count_ptr = GetSidSubAuthorityCount(tml.Label.Sid);
            if count_ptr.is_null() || *count_ptr == 0 {
                return false;
            }
            let rid_ptr = GetSidSubAuthority(tml.Label.Sid, (*count_ptr as u32) - 1);
            if rid_ptr.is_null() {
                return false;
            }
            *rid_ptr >= SECURITY_MANDATORY_MEDIUM_RID
        })();

        let _ = CloseHandle(token);

        let caller_sid = user_res?;
        if caller_sid != authorized_sid && caller_sid != "S-1-5-18" {
            return Err("unauthorized_sid");
        }
        if !integrity_ok {
            return Err("integrity_too_low");
        }
    }
    Ok(client_pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sddl_builder_is_canonical_and_omits_create_pipe_instance() {
        let sid = "S-1-5-21-123456789-987654321-111222333-1001";
        let sddl = build_pipe_sddl(sid).unwrap();
        let deny_nu = sddl.find("(D;;GA;;;NU)").unwrap();
        let allow_sid = sddl.find(&format!("(A;;0x0012019b;;;{sid})")).unwrap();
        assert!(deny_nu < allow_sid, "DENY ACEs must precede ALLOW ACEs");
        assert!(sddl.contains("(D;;GA;;;AN)"));
        assert!(sddl.contains("(A;;GA;;;SY)"));
        assert!(sddl.contains("(A;;GA;;;BA)"));
        assert!(sddl.contains("S:(ML;;NW;;;ME)"));
        assert!(!sddl.contains("GRGW"));
        assert!(build_pipe_sddl("S-1-1-0").is_err());
        assert!(build_pipe_sddl("S-1-5-21-1-2)(A;;GA;;;WD").is_err());
        assert!(build_pipe_sddl("S-1-5-21-999999999999-1-2-3").is_err());
    }
}

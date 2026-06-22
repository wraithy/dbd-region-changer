use crate::aws_ranges;
use crate::dns;
use crate::hosts::{self, Entry};
use crate::ping;
use crate::regions::{self, Region};
use std::net::IpAddr;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct AppliedState {
    pub region_code: Option<String>,
    pub pretty_name: Option<String>,
    pub entry_count: usize,
}

#[derive(Debug, Serialize, thiserror::Error)]
#[serde(tag = "kind", content = "message")]
pub enum CmdError {
    #[error("regions: {0}")]
    Regions(String),
    #[error("dns: {0}")]
    Dns(String),
    #[error("hosts: {0}")]
    Hosts(String),
    #[error("ranges: {0}")]
    Ranges(String),
    #[error("unknown region: {0}")]
    UnknownRegion(String),
}

impl From<regions::RegionError> for CmdError {
    fn from(e: regions::RegionError) -> Self { Self::Regions(e.to_string()) }
}
impl From<dns::DnsError> for CmdError {
    fn from(e: dns::DnsError) -> Self { Self::Dns(e.to_string()) }
}
impl From<hosts::HostsError> for CmdError {
    fn from(e: hosts::HostsError) -> Self { Self::Hosts(e.to_string()) }
}
impl From<aws_ranges::RangesError> for CmdError {
    fn from(e: aws_ranges::RangesError) -> Self { Self::Ranges(e.to_string()) }
}

#[tauri::command]
pub async fn list_regions() -> Result<Vec<Region>, CmdError> {
    Ok(regions::fetch_regions().await?)
}

#[tauri::command]
pub async fn current_region() -> Result<AppliedState, CmdError> {
    let path = hosts::system_hosts_path();
    let entries = hosts::read_tagged(&path)?;

    let Some(applied_ip) = entries.first().map(|e| e.ip) else {
        return Ok(AppliedState { region_code: None, pretty_name: None, entry_count: 0 });
    };

    let prefixes = aws_ranges::fetch_prefixes().await?;
    let Some(code) = aws_ranges::region_for_ip(&prefixes, applied_ip) else {
        return Ok(AppliedState {
            region_code: None,
            pretty_name: None,
            entry_count: entries.len(),
        });
    };

    let all = regions::fetch_regions().await?;
    let pretty = all.iter().find(|r| r.region_code == code).map(|r| r.pretty_name.clone());

    Ok(AppliedState {
        region_code: Some(code),
        pretty_name: pretty,
        entry_count: entries.len(),
    })
}

#[tauri::command]
pub async fn apply_region(region_code: String) -> Result<AppliedState, CmdError> {
    let all = regions::fetch_regions().await?;
    let target = all.iter().find(|r| r.region_code == region_code)
        .ok_or_else(|| CmdError::UnknownRegion(region_code.clone()))?
        .clone();

    let endpoint_ip = dns::resolve_a(&target.endpoint).await?;
    let dualstack_ip = dns::resolve_a(&target.dualstack).await?;

    // `all` covers every region AWS publishes (sourced from ip-ranges.json), not
    // just the docs-table subset. DBD probes gamelift-ping endpoints for regions
    // (e.g. ap-east-1) outside that subset; if those aren't redirected they
    // resolve to their real IP and leak matchmaking to that region.
    let mut entries = Vec::with_capacity(all.len() * 2);
    for r in &all {
        entries.push(Entry { ip: endpoint_ip, hostname: r.endpoint.clone() });
        entries.push(Entry { ip: dualstack_ip, hostname: r.dualstack.clone() });
    }

    let path = hosts::system_hosts_path();
    hosts::replace_tagged(&path, &entries)?;

    Ok(AppliedState {
        region_code: Some(target.region_code),
        pretty_name: Some(target.pretty_name),
        entry_count: entries.len(),
    })
}

#[tauri::command]
pub async fn revert() -> Result<AppliedState, CmdError> {
    let path = hosts::system_hosts_path();
    hosts::clear_tagged(&path)?;
    Ok(AppliedState { region_code: None, pretty_name: None, entry_count: 0 })
}

#[tauri::command]
pub async fn ping_region(beacon: String) -> Result<Option<u32>, CmdError> {
    let ip = dns::resolve_a(&beacon).await?;
    Ok(ping::udp_ping(IpAddr::V4(ip)).await)
}

#[tauri::command]
pub fn open_url(url: String) -> Result<String, CmdError> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(CmdError::Hosts(format!("refusing non-http(s) url: {url}")));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let exe = find_default_browser_exe()
            .ok_or_else(|| CmdError::Hosts("could not locate default browser executable".into()))?;

        let task_name = format!("DBDRegionChanger_OpenUrl_{}", std::process::id());

        let tr = format!("\"{}\" \"{}\"", exe, url);
        let create = std::process::Command::new("schtasks.exe")
            .args([
                "/create", "/tn", &task_name,
                "/tr", &tr,
                "/sc", "once", "/st", "00:00",
                "/it", "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| CmdError::Hosts(format!("schtasks create spawn: {e}")))?;
        if !create.status.success() {
            return Err(CmdError::Hosts(format!(
                "schtasks create failed: {} {}",
                String::from_utf8_lossy(&create.stdout),
                String::from_utf8_lossy(&create.stderr),
            )));
        }

        let run = std::process::Command::new("schtasks.exe")
            .args(["/run", "/tn", &task_name])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| CmdError::Hosts(format!("schtasks run spawn: {e}")))?;

        let _ = std::process::Command::new("schtasks.exe")
            .args(["/delete", "/tn", &task_name, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        if !run.status.success() {
            return Err(CmdError::Hosts(format!(
                "schtasks run failed: {} {}",
                String::from_utf8_lossy(&run.stdout),
                String::from_utf8_lossy(&run.stderr),
            )));
        }
        return Ok(format!("launched via schtasks: {exe}"));
    }
    #[allow(unreachable_code)]
    Ok("non-windows: noop".to_string())
}

#[cfg(windows)]
fn find_default_browser_exe() -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    let prog_id: String = hkcu
        .open_subkey(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice")
        .and_then(|k| k.get_value("ProgId"))
        .or_else(|_| {
            hkcu.open_subkey(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice")
                .and_then(|k| k.get_value("ProgId"))
        })
        .ok()?;

    let subpath = format!(r"Software\Classes\{}\shell\open\command", prog_id);
    let cmd: String = hkcu
        .open_subkey(&subpath)
        .and_then(|k| k.get_value(""))
        .or_else(|_| hklm.open_subkey(&subpath).and_then(|k| k.get_value("")))
        .ok()?;

    let exe = extract_exe_from_command(&cmd)?;
    if std::path::Path::new(&exe).exists() { Some(exe) } else { None }
}

#[cfg(windows)]
fn extract_exe_from_command(cmd: &str) -> Option<String> {
    let cmd = cmd.trim();
    if cmd.starts_with('"') {
        let end = cmd[1..].find('"')? + 1;
        Some(cmd[1..end].to_string())
    } else {
        Some(cmd.split_whitespace().next()?.to_string())
    }
}

#[tauri::command]
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStrExt;
        let path: Vec<u16> = OsString::from(r"C:\Windows\System32\drivers\etc\hosts")
            .encode_wide().chain(std::iter::once(0)).collect();
        unsafe {
            extern "system" {
                fn CreateFileW(
                    lpFileName: *const u16, dwDesiredAccess: u32, dwShareMode: u32,
                    lpSecurityAttributes: *mut std::ffi::c_void, dwCreationDisposition: u32,
                    dwFlagsAndAttributes: u32, hTemplateFile: *mut std::ffi::c_void,
                ) -> *mut std::ffi::c_void;
                fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
            }
            const GENERIC_WRITE: u32 = 0x40000000;
            const OPEN_EXISTING: u32 = 3;
            const FILE_SHARE_READ: u32 = 1;
            let h = CreateFileW(path.as_ptr(), GENERIC_WRITE, FILE_SHARE_READ,
                std::ptr::null_mut(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if h as isize == -1 { return false; }
            CloseHandle(h);
            true
        }
    }
    #[cfg(not(windows))]
    { false }
}

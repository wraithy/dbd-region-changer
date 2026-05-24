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

#[tauri::command]
pub async fn list_regions() -> Result<Vec<Region>, CmdError> {
    Ok(regions::fetch_regions().await?)
}

#[tauri::command]
pub async fn current_region() -> Result<AppliedState, CmdError> {
    let path = hosts::system_hosts_path();
    let entries = hosts::read_tagged(&path)?;
    let applied_code = hosts::read_applied_region(&path)?;

    let Some(code) = applied_code else {
        return Ok(AppliedState { region_code: None, pretty_name: None, entry_count: entries.len() });
    };

    let all = regions::fetch_regions().await?;
    let pretty = all.iter()
        .find(|r| r.region_code == code)
        .map(|r| r.pretty_name.clone());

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

    let mut entries = Vec::with_capacity(all.len() * 2);
    for r in &all {
        entries.push(Entry { ip: endpoint_ip, hostname: r.endpoint.clone() });
        entries.push(Entry { ip: dualstack_ip, hostname: r.dualstack.clone() });
    }

    let path = hosts::system_hosts_path();
    hosts::replace_tagged_with_region(&path, &target.region_code, &entries)?;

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
pub async fn ping_region(endpoint: String) -> Result<Option<u32>, CmdError> {
    let ip = dns::resolve_a(&endpoint).await?;
    Ok(ping::tcp_ping(IpAddr::V4(ip)).await)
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

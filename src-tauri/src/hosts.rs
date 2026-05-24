use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

pub const TAG: &str = "# DBD Region Changer by Wraith (wth.gg)";
const REGION_MARKER_PREFIX: &str = "# DBD Region Changer by Wraith (wth.gg) region=";

#[derive(Debug, thiserror::Error)]
pub enum HostsError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub ip: Ipv4Addr,
    pub hostname: String,
}

pub fn system_hosts_path() -> PathBuf {
    PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
}

pub fn read_tagged(path: &Path) -> Result<Vec<Entry>, HostsError> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_tagged(&content))
}

pub fn read_applied_region(path: &Path) -> Result<Option<String>, HostsError> {
    let content = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(code) = trimmed.strip_prefix(REGION_MARKER_PREFIX) {
            return Ok(Some(code.trim().to_string()));
        }
    }
    Ok(None)
}

fn parse_tagged(content: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if !line.ends_with(TAG) { continue; }
        let without_tag = line[..line.len() - TAG.len()].trim();
        let mut parts = without_tag.split_whitespace();
        let (Some(ip_s), Some(host)) = (parts.next(), parts.next()) else { continue; };
        let Ok(ip) = ip_s.parse::<Ipv4Addr>() else { continue; };
        entries.push(Entry { ip, hostname: host.to_string() });
    }
    entries
}

pub fn replace_tagged(path: &Path, new_entries: &[Entry]) -> Result<(), HostsError> {
    let original = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };

    let mut kept: Vec<&str> = original.lines()
        .filter(|l| {
            let t = l.trim_end();
            !t.ends_with(TAG) && !t.trim_start().starts_with(REGION_MARKER_PREFIX)
        })
        .collect();
    while kept.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        kept.pop();
    }

    let mut out = kept.join("\n");
    if !out.is_empty() { out.push('\n'); }
    for e in new_entries {
        out.push_str(&format!("{} {} {}\n", e.ip, e.hostname, TAG));
    }

    write_atomic(path, out.as_bytes())
}

pub fn replace_tagged_with_region(path: &Path, region_code: &str, new_entries: &[Entry]) -> Result<(), HostsError> {
    let original = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };

    let mut kept: Vec<&str> = original.lines()
        .filter(|l| {
            let t = l.trim_end();
            !t.ends_with(TAG) && !t.trim_start().starts_with(REGION_MARKER_PREFIX)
        })
        .collect();
    while kept.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        kept.pop();
    }

    let mut out = kept.join("\n");
    if !out.is_empty() { out.push('\n'); }
    out.push_str(&format!("{}{}\n", REGION_MARKER_PREFIX, region_code));
    for e in new_entries {
        out.push_str(&format!("{} {} {}\n", e.ip, e.hostname, TAG));
    }

    write_atomic(path, out.as_bytes())
}

pub fn clear_tagged(path: &Path) -> Result<(), HostsError> {
    replace_tagged(path, &[])
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), HostsError> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = dir.join(format!(".{}.tmp", path.file_name().and_then(|s| s.to_str()).unwrap_or("hosts")));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_hosts(initial: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("hosts");
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(initial.as_bytes()).unwrap();
        (dir, p)
    }

    #[test]
    fn parse_tagged_extracts_only_tagged_lines() {
        let content = format!(
            "127.0.0.1 localhost\n1.2.3.4 a.example.com {}\n5.6.7.8 untagged.com\n9.10.11.12 b.example.com {}\n",
            TAG, TAG
        );
        let entries = parse_tagged(&content);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].hostname, "a.example.com");
        assert_eq!(entries[1].hostname, "b.example.com");
    }

    #[test]
    fn replace_tagged_preserves_untagged_and_swaps_tagged() {
        let initial = format!(
            "127.0.0.1 localhost\n1.1.1.1 old.example.com {}\n",
            TAG
        );
        let (_d, p) = temp_hosts(&initial);
        let new_entries = vec![
            Entry { ip: "2.2.2.2".parse().unwrap(), hostname: "new.example.com".into() },
        ];
        replace_tagged(&p, &new_entries).unwrap();

        let content = std::fs::read_to_string(&p).unwrap();
        assert!(content.contains("127.0.0.1 localhost"));
        assert!(!content.contains("old.example.com"));
        assert!(content.contains("2.2.2.2 new.example.com"));
        assert!(content.contains(TAG));

        let parsed = read_tagged(&p).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].hostname, "new.example.com");
    }

    #[test]
    fn clear_tagged_removes_all_tagged_entries() {
        let initial = format!(
            "127.0.0.1 localhost\n1.1.1.1 a {}\n2.2.2.2 b {}\n",
            TAG, TAG
        );
        let (_d, p) = temp_hosts(&initial);
        clear_tagged(&p).unwrap();
        let parsed = read_tagged(&p).unwrap();
        assert_eq!(parsed.len(), 0);
        let content = std::fs::read_to_string(&p).unwrap();
        assert!(content.contains("127.0.0.1 localhost"));
    }

    #[test]
    fn region_marker_round_trip() {
        let (_d, p) = temp_hosts("127.0.0.1 localhost\n");
        let new_entries = vec![
            Entry { ip: "1.1.1.1".parse().unwrap(), hostname: "a".into() },
        ];
        replace_tagged_with_region(&p, "eu-west-1", &new_entries).unwrap();
        let code = read_applied_region(&p).unwrap();
        assert_eq!(code.as_deref(), Some("eu-west-1"));

        replace_tagged_with_region(&p, "us-east-1", &new_entries).unwrap();
        let code = read_applied_region(&p).unwrap();
        assert_eq!(code.as_deref(), Some("us-east-1"), "marker should be replaced, not duplicated");

        clear_tagged(&p).unwrap();
        let code = read_applied_region(&p).unwrap();
        assert_eq!(code, None, "marker should be removed by clear_tagged");

        let content = std::fs::read_to_string(&p).unwrap();
        assert!(content.contains("127.0.0.1 localhost"), "user entries preserved");
    }

    #[test]
    fn replace_tagged_on_missing_file_creates_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("hosts");
        let new_entries = vec![
            Entry { ip: "3.3.3.3".parse().unwrap(), hostname: "x.example.com".into() },
        ];
        replace_tagged(&p, &new_entries).unwrap();
        assert!(p.exists());
        let parsed = read_tagged(&p).unwrap();
        assert_eq!(parsed.len(), 1);
    }
}

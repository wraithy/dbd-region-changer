use serde::Deserialize;
use std::net::Ipv4Addr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const IP_RANGES_URL: &str = "https://ip-ranges.amazonaws.com/ip-ranges.json";
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, thiserror::Error)]
pub enum RangesError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid prefix: {0}")]
    BadPrefix(String),
}

#[derive(Debug, Deserialize)]
struct RawRanges {
    prefixes: Vec<RawPrefix>,
}

#[derive(Debug, Deserialize)]
struct RawPrefix {
    ip_prefix: String,
    region: String,
    service: String,
}

#[derive(Debug, Clone)]
pub struct Prefix {
    network: u32,
    mask: u32,
    pub region: String,
    pub service: String,
}

impl Prefix {
    fn contains(&self, ip: Ipv4Addr) -> bool {
        let ip_u32: u32 = ip.into();
        (ip_u32 & self.mask) == self.network
    }
}

struct Cache {
    prefixes: Vec<Prefix>,
    fetched_at: Instant,
}

fn cache() -> &'static Mutex<Option<Cache>> {
    static CACHE: OnceLock<Mutex<Option<Cache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub async fn fetch_prefixes() -> Result<Vec<Prefix>, RangesError> {
    let mut guard = cache().lock().await;
    if let Some(c) = guard.as_ref() {
        if c.fetched_at.elapsed() < CACHE_TTL {
            return Ok(c.prefixes.clone());
        }
    }

    let client = reqwest::Client::builder()
        .timeout(FETCH_TIMEOUT)
        .build()?;
    let raw: RawRanges = client.get(IP_RANGES_URL).send().await?.error_for_status()?.json().await?;
    let prefixes: Vec<Prefix> = raw.prefixes.into_iter()
        .filter_map(|p| parse_cidr(&p.ip_prefix).ok().map(|(network, mask)| Prefix {
            network, mask, region: p.region, service: p.service,
        }))
        .collect();
    *guard = Some(Cache { prefixes: prefixes.clone(), fetched_at: Instant::now() });
    Ok(prefixes)
}

pub fn all_region_codes(prefixes: &[Prefix]) -> Vec<String> {
    let mut codes: Vec<String> = prefixes
        .iter()
        .map(|p| p.region.clone())
        .filter(|r| r != "GLOBAL")
        .collect();
    codes.sort();
    codes.dedup();
    codes
}

pub fn region_for_ip(prefixes: &[Prefix], ip: Ipv4Addr) -> Option<String> {
    let mut best_match: Option<&Prefix> = None;
    let mut best_mask: u32 = 0;
    for p in prefixes {
        if p.service != "EC2" { continue; }
        if p.contains(ip) && p.mask >= best_mask {
            best_mask = p.mask;
            best_match = Some(p);
        }
    }
    best_match.map(|p| p.region.clone())
}

fn parse_cidr(s: &str) -> Result<(u32, u32), RangesError> {
    let (ip_s, bits_s) = s.split_once('/').ok_or_else(|| RangesError::BadPrefix(s.to_string()))?;
    let ip: Ipv4Addr = ip_s.parse().map_err(|_| RangesError::BadPrefix(s.to_string()))?;
    let bits: u32 = bits_s.parse().map_err(|_| RangesError::BadPrefix(s.to_string()))?;
    if bits > 32 { return Err(RangesError::BadPrefix(s.to_string())); }
    let mask = if bits == 0 { 0 } else { (!0u32) << (32 - bits) };
    let network = u32::from(ip) & mask;
    Ok((network, mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(cidr: &str, region: &str) -> Prefix {
        let (network, mask) = parse_cidr(cidr).unwrap();
        Prefix { network, mask, region: region.into(), service: "EC2".into() }
    }

    #[test]
    fn cidr_parse_basic() {
        let (network, mask) = parse_cidr("10.0.0.0/8").unwrap();
        assert_eq!(mask, 0xFF000000);
        assert_eq!(network, 0x0A000000);
    }

    #[test]
    fn all_region_codes_dedups_and_drops_global() {
        let mut prefixes = vec![
            p("3.5.66.0/24", "us-east-1"),
            p("52.95.0.0/16", "eu-west-1"),
            p("3.0.0.0/8", "us-east-1"),
        ];
        prefixes.push(p("13.32.0.0/15", "GLOBAL"));
        let codes = all_region_codes(&prefixes);
        assert_eq!(codes, vec!["eu-west-1".to_string(), "us-east-1".to_string()]);
    }

    #[test]
    fn region_lookup_finds_match() {
        let prefixes = vec![
            p("3.5.66.0/24", "us-east-1"),
            p("52.95.0.0/16", "eu-west-1"),
        ];
        let ip: Ipv4Addr = "3.5.66.97".parse().unwrap();
        assert_eq!(region_for_ip(&prefixes, ip).as_deref(), Some("us-east-1"));
    }

    #[test]
    fn region_lookup_prefers_more_specific() {
        let prefixes = vec![
            p("3.0.0.0/8", "us-east-1"),
            p("3.5.66.0/24", "eu-west-1"),
        ];
        let ip: Ipv4Addr = "3.5.66.97".parse().unwrap();
        assert_eq!(region_for_ip(&prefixes, ip).as_deref(), Some("eu-west-1"));
    }

    #[test]
    fn region_lookup_returns_none_for_no_match() {
        let prefixes = vec![p("3.5.66.0/24", "us-east-1")];
        let ip: Ipv4Addr = "8.8.8.8".parse().unwrap();
        assert_eq!(region_for_ip(&prefixes, ip), None);
    }

    #[test]
    fn region_lookup_ignores_non_ec2_service() {
        let mut prefixes = vec![p("3.5.66.0/24", "us-east-1")];
        prefixes[0].service = "S3".into();
        let ip: Ipv4Addr = "3.5.66.97".parse().unwrap();
        assert_eq!(region_for_ip(&prefixes, ip), None);
    }

    #[tokio::test]
    #[ignore]
    async fn live_fetch_returns_ec2_prefixes() {
        let prefixes = fetch_prefixes().await.expect("live fetch should succeed");
        let ec2 = prefixes.iter().filter(|p| p.service == "EC2").count();
        assert!(ec2 >= 100, "expected at least 100 EC2 prefixes, got {}", ec2);
    }
}

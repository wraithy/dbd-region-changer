use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

use crate::aws_ranges;
use crate::dns;
use crate::ping;

const CACHE_TTL: Duration = Duration::from_secs(60 * 60);

struct Cache {
    regions: Vec<Region>,
    fetched_at: Instant,
}

fn cache() -> &'static Mutex<Option<Cache>> {
    static CACHE: OnceLock<Mutex<Option<Cache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Region {
    pub pretty_name: String,
    pub region_code: String,
    pub endpoint: String,
    pub dualstack: String,
}

impl Region {
    pub fn from_code(pretty_name: String, region_code: String) -> Self {
        let endpoint = format!("gamelift.{}.amazonaws.com", region_code);
        let dualstack = format!("gamelift-ping.{}.api.aws", region_code);
        Self { pretty_name, region_code, endpoint, dualstack }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RegionError {
    #[error("ranges: {0}")]
    Ranges(#[from] aws_ranges::RangesError),
}

/// Human-readable name for an AWS region code. Codes we recognise get a
/// continent-direction label plus the city in brackets where known; anything
/// unrecognised falls back to the raw code so new AWS regions still show up.
fn pretty_name_for(code: &str) -> String {
    let known = match code {
        "us-east-1" => "US East (N. Virginia)",
        "us-east-2" => "US East (Ohio)",
        "us-west-1" => "US West (N. California)",
        "us-west-2" => "US West (Oregon)",
        "ca-central-1" => "Canada (Central)",
        "ca-west-1" => "Canada West (Calgary)",
        "sa-east-1" => "South America (São Paulo)",
        "eu-west-1" => "Europe (Ireland)",
        "eu-west-2" => "Europe (London)",
        "eu-west-3" => "Europe (Paris)",
        "eu-central-1" => "Europe (Frankfurt)",
        "eu-central-2" => "Europe (Zurich)",
        "eu-north-1" => "Europe (Stockholm)",
        "eu-south-1" => "Europe (Milan)",
        "eu-south-2" => "Europe (Spain)",
        "me-south-1" => "Middle East (Bahrain)",
        "me-central-1" => "Middle East (UAE)",
        "af-south-1" => "Africa (Cape Town)",
        "ap-east-1" => "Asia Pacific (Hong Kong)",
        "ap-south-1" => "Asia Pacific (Mumbai)",
        "ap-south-2" => "Asia Pacific (Hyderabad)",
        "ap-northeast-1" => "Asia Pacific (Tokyo)",
        "ap-northeast-2" => "Asia Pacific (Seoul)",
        "ap-northeast-3" => "Asia Pacific (Osaka)",
        "ap-southeast-1" => "Asia Pacific (Singapore)",
        "ap-southeast-2" => "Asia Pacific (Sydney)",
        "ap-southeast-3" => "Asia Pacific (Jakarta)",
        "ap-southeast-4" => "Asia Pacific (Melbourne)",
        "ap-southeast-5" => "Asia Pacific (Malaysia)",
        "ap-southeast-7" => "Asia Pacific (Thailand)",
        "il-central-1" => "Israel (Tel Aviv)",
        _ => return code.to_string(),
    };
    known.to_string()
}

pub async fn fetch_regions() -> Result<Vec<Region>, RegionError> {
    let mut guard = cache().lock().await;
    if let Some(c) = guard.as_ref() {
        if c.fetched_at.elapsed() < CACHE_TTL {
            return Ok(c.regions.clone());
        }
    }

    let prefixes = aws_ranges::fetch_prefixes().await?;
    let candidates: Vec<Region> = aws_ranges::all_region_codes(&prefixes)
        .into_iter()
        .map(|code| Region::from_code(pretty_name_for(&code), code))
        .collect();

    // ip-ranges.json lists every AWS region, but DBD only matchmakes through
    // regions with a reachable GameLift ping beacon. Keep a region only if its
    // beacon actually answers a UDP ping (some regions resolve but never respond,
    // e.g. restricted opt-in regions) so the list matches what we can measure.
    // Probe concurrently to keep first-load latency down.
    let mut set = tokio::task::JoinSet::new();
    for r in candidates {
        set.spawn(async move {
            let ip = dns::resolve_a(&r.dualstack).await.ok()?;
            ping::udp_ping(std::net::IpAddr::V4(ip)).await.map(|_| r)
        });
    }
    let mut regions: Vec<Region> = Vec::new();
    while let Some(res) = set.join_next().await {
        if let Ok(Some(r)) = res {
            regions.push(r);
        }
    }
    regions.sort_by(|a, b| a.region_code.cmp(&b.region_code));

    *guard = Some(Cache { regions: regions.clone(), fetched_at: Instant::now() });
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_from_code_builds_expected_hostnames() {
        let r = Region::from_code("US East (N. Virginia)".into(), "us-east-1".into());
        assert_eq!(r.endpoint, "gamelift.us-east-1.amazonaws.com");
        assert_eq!(r.dualstack, "gamelift-ping.us-east-1.api.aws");
    }

    #[test]
    fn pretty_name_known_code_has_city() {
        assert_eq!(pretty_name_for("ap-east-1"), "Asia Pacific (Hong Kong)");
        assert_eq!(pretty_name_for("eu-west-1"), "Europe (Ireland)");
    }

    #[test]
    fn pretty_name_unknown_code_falls_back_to_raw() {
        assert_eq!(pretty_name_for("xx-nowhere-9"), "xx-nowhere-9");
    }

    #[tokio::test]
    #[ignore]
    async fn fetch_regions_live_filters_to_gamelift_regions() {
        let regions = fetch_regions().await.expect("live fetch should succeed");
        // Live GameLift regions number ~23, well under the ~40 AWS regions.
        assert!(regions.len() >= 10, "got {} regions", regions.len());
        assert!(regions.len() < 35, "expected dead regions filtered out, got {}", regions.len());
        // Real fleets are kept...
        assert!(regions.iter().any(|r| r.region_code == "us-east-1"));
        assert!(regions.iter().any(|r| r.region_code == "ap-east-1"));
        // ...regions with no fleet, or whose beacon never answers, are dropped.
        assert!(!regions.iter().any(|r| r.region_code == "eusc-de-east-1"));
        assert!(!regions.iter().any(|r| r.region_code == "us-gov-west-1"));
        assert!(!regions.iter().any(|r| r.region_code == "me-south-1"));
    }
}

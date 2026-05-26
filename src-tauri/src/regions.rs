use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const GAMELIFT_DOCS_URL: &str = "https://docs.aws.amazon.com/general/latest/gr/gamelift.html";
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_TTL: Duration = Duration::from_secs(300);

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
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("aws docs page layout changed: {0}")]
    ParseLayout(&'static str),
}

pub async fn fetch_regions() -> Result<Vec<Region>, RegionError> {
    let mut guard = cache().lock().await;
    if let Some(c) = guard.as_ref() {
        if c.fetched_at.elapsed() < CACHE_TTL {
            return Ok(c.regions.clone());
        }
    }

    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .timeout(FETCH_TIMEOUT)
        .build()?;
    let html = client.get(GAMELIFT_DOCS_URL).send().await?.error_for_status()?.text().await?;
    let regions = parse_regions(&html)?;
    *guard = Some(Cache { regions: regions.clone(), fetched_at: Instant::now() });
    Ok(regions)
}

pub fn parse_regions(html: &str) -> Result<Vec<Region>, RegionError> {
    let doc = Html::parse_document(html);
    let table_sel = Selector::parse("div.table-contents").unwrap();
    let row_sel = Selector::parse("tr").unwrap();
    let cell_sel = Selector::parse("td").unwrap();

    let table = doc.select(&table_sel).next().ok_or(RegionError::ParseLayout("no div.table-contents"))?;

    let mut regions = Vec::new();
    for row in table.select(&row_sel) {
        let cells: Vec<_> = row.select(&cell_sel).collect();
        if cells.len() < 2 { continue; }
        let pretty = cells[0].text().collect::<String>().trim().to_string();
        let code = cells[1].text().collect::<String>().trim().to_string();
        if pretty.is_empty() || code.is_empty() { continue; }
        regions.push(Region::from_code(pretty, code));
    }

    if regions.is_empty() {
        return Err(RegionError::ParseLayout("no rows extracted from table"));
    }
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
    fn parse_regions_handles_minimal_table() {
        let html = r#"
            <html><body>
            <div class="table-contents">
              <table>
                <tr><th>Region Name</th><th>Region</th></tr>
                <tr><td>US East (N. Virginia)</td><td>us-east-1</td></tr>
                <tr><td>EU (Ireland)</td><td>eu-west-1</td></tr>
              </table>
            </div>
            </body></html>
        "#;
        let regions = parse_regions(html).unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0].region_code, "us-east-1");
        assert_eq!(regions[1].region_code, "eu-west-1");
    }

    #[test]
    fn parse_regions_errors_when_table_missing() {
        let html = "<html><body><p>nothing here</p></body></html>";
        assert!(parse_regions(html).is_err());
    }

    #[tokio::test]
    #[ignore]
    async fn fetch_regions_live_returns_at_least_ten() {
        let regions = fetch_regions().await.expect("live fetch should succeed");
        assert!(regions.len() >= 10, "got {} regions", regions.len());
        assert!(regions.iter().any(|r| r.region_code == "us-east-1"));
    }
}

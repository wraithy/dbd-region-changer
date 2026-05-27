use serde::Deserialize;
use std::net::Ipv4Addr;
use std::str::FromStr;

const DOH_PROVIDERS: &[(&str, &str)] = &[
    ("cloudflare", "https://cloudflare-dns.com/dns-query"),
    ("quad9", "https://dns.quad9.net/dns-query"),
];

#[derive(Debug, thiserror::Error)]
pub enum DnsError {
    #[error("all DoH providers failed")]
    AllProvidersFailed,
    #[error("no A record for {0}")]
    NoARecord(String),
}

#[derive(Debug, Deserialize)]
struct DohResponse {
    #[serde(rename = "Answer", default)]
    answer: Vec<DohAnswer>,
}

#[derive(Debug, Deserialize)]
struct DohAnswer {
    #[serde(rename = "type")]
    record_type: u16,
    data: String,
}

pub async fn resolve_a(hostname: &str) -> Result<Ipv4Addr, DnsError> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|_| DnsError::AllProvidersFailed)?;

    for (_name, url) in DOH_PROVIDERS {
        match query_provider(&client, url, hostname).await {
            Ok(ip) => return Ok(ip),
            Err(_) => continue,
        }
    }
    Err(DnsError::AllProvidersFailed)
}

async fn query_provider(client: &reqwest::Client, url: &str, hostname: &str) -> Result<Ipv4Addr, DnsError> {
    let resp = client
        .get(url)
        .header("accept", "application/dns-json")
        .query(&[("name", hostname), ("type", "A"), ("ct", "application/dns-json")])
        .send()
        .await
        .map_err(|_| DnsError::AllProvidersFailed)?
        .error_for_status()
        .map_err(|_| DnsError::AllProvidersFailed)?
        .json::<DohResponse>()
        .await
        .map_err(|_| DnsError::AllProvidersFailed)?;

    let a_record = resp
        .answer
        .into_iter()
        .find(|a| a.record_type == 1)
        .ok_or_else(|| DnsError::NoARecord(hostname.to_string()))?;

    Ipv4Addr::from_str(&a_record.data).map_err(|_| DnsError::NoARecord(hostname.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore]
    async fn resolve_live_aws_hostname() {
        let ip = resolve_a("gamelift.us-east-1.amazonaws.com").await.expect("should resolve");
        assert!(!ip.is_unspecified());
    }
}

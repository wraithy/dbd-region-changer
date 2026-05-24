use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::time::timeout;

const PING_TIMEOUT: Duration = Duration::from_millis(2500);
const PING_PORT: u16 = 443;

pub async fn tcp_ping(ip: IpAddr) -> Option<u32> {
    let addr = SocketAddr::new(ip, PING_PORT);
    let start = Instant::now();
    match timeout(PING_TIMEOUT, TcpStream::connect(addr)).await {
        Ok(Ok(_stream)) => Some(start.elapsed().as_millis() as u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[tokio::test]
    #[ignore]
    async fn tcp_ping_cloudflare_succeeds() {
        let ip = IpAddr::from_str("1.1.1.1").unwrap();
        let ms = tcp_ping(ip).await.expect("cloudflare should be reachable");
        assert!(ms < 2500);
    }

    #[tokio::test]
    async fn tcp_ping_unreachable_returns_none() {
        let ip = IpAddr::from_str("10.255.255.1").unwrap();
        assert!(tcp_ping(ip).await.is_none());
    }
}

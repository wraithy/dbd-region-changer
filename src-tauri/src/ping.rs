use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::time::timeout;

const PING_TIMEOUT: Duration = Duration::from_millis(2500);
// GameLift UDP ping beacons listen on 7770 and echo back any non-empty payload
// (<300 bytes); round-trip time is the latency. This matches how the game client
// measures latency, and works for ping-beacon-only regions that have no
// TCP-reachable service endpoint.
const PING_PORT: u16 = 7770;
const PING_PAYLOAD: &[u8] = b"ping";

pub async fn udp_ping(ip: IpAddr) -> Option<u32> {
    let bind_addr: SocketAddr = match ip {
        IpAddr::V4(_) => "0.0.0.0:0".parse().unwrap(),
        IpAddr::V6(_) => "[::]:0".parse().unwrap(),
    };
    let sock = UdpSocket::bind(bind_addr).await.ok()?;
    sock.connect(SocketAddr::new(ip, PING_PORT)).await.ok()?;

    let start = Instant::now();
    sock.send(PING_PAYLOAD).await.ok()?;

    let mut buf = [0u8; 512];
    match timeout(PING_TIMEOUT, sock.recv(&mut buf)).await {
        Ok(Ok(_)) => Some(start.elapsed().as_millis() as u32),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[tokio::test]
    async fn udp_ping_unreachable_returns_none() {
        // No beacon on this private address; recv should time out.
        let ip = IpAddr::from_str("10.255.255.1").unwrap();
        assert!(udp_ping(ip).await.is_none());
    }

    #[tokio::test]
    #[ignore]
    async fn udp_ping_live_eu_beacon_succeeds() {
        // gamelift-ping.eu-west-1.api.aws beacon (resolve fresh before running).
        let ip = IpAddr::from_str("3.255.113.124").unwrap();
        let ms = udp_ping(ip).await.expect("eu beacon should echo");
        assert!(ms < 2500);
    }
}

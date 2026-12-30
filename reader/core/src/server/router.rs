//! What tells a network from another: its router, by the address of its hardware. It is
//! the same for every Wi-Fi of a house, when their names are not, and two networks that
//! give the same addresses do not have the same one.

use std::fs;
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs as _, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use ureq::http::Uri;

const ROUTES: &str = "/proc/net/route";
const NEIGHBOURS: &str = "/proc/net/arp";
/// A router of the same network is known well before.
const KNOWN_WITHIN: Duration = Duration::from_secs(1);
/// The port of what drops all that it is sent (RFC 863).
const DISCARD: u16 = 9;

/// The routers of the networks where this device is, the one that it uses first. There
/// are none where the system does not tell, as on a recent Android.
pub(super) fn routers() -> Vec<String> {
    known_now(&gateways_now())
}

/// The router that tells the network where a server was found at this address. A public
/// address leads to the same server from everywhere.
pub(super) fn of_home(address: &str) -> Option<String> {
    let uri: Uri = address.parse().ok()?;
    let mut found = (uri.host()?, 0).to_socket_addrs().ok()?;
    let is_private = found.any(|it| match it.ip() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    });
    is_private.then(|| met(&gateways_now()).into_iter().next())?
}

/// Whether this device uses this router; `None` when the system does not tell.
pub(super) fn is_behind(router: &str) -> Option<bool> {
    let gateways = gateways_now();
    (!gateways.is_empty()).then(|| met(&gateways).iter().any(|it| it == router))
}

fn gateways_now() -> Vec<Ipv4Addr> {
    gateways(&fs::read_to_string(ROUTES).unwrap_or_default())
}

/// The addresses of the hardware of these, once the system had to look for those that
/// it did not talk to lately.
fn met(gateways: &[Ipv4Addr]) -> Vec<String> {
    let start = Instant::now();
    loop {
        let met = known_now(gateways);
        if met.len() >= gateways.len() || start.elapsed() > KNOWN_WITHIN {
            return met;
        }
        for gateway in gateways {
            // Whether it is sent matters less than that the system has to look.
            UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
                .and_then(|socket| socket.send_to(&[], (*gateway, DISCARD)))
                .ok();
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// What leads out of the networks in this table of the kernel, by preference.
fn gateways(routes: &str) -> Vec<Ipv4Addr> {
    let mut gateways: Vec<_> = routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let [_, "00000000", gateway, _, _, _, metric, ..] = fields[..] else {
                return None;
            };
            // As it is in the memory of the machine.
            let gateway = u32::from_str_radix(gateway, 16).ok()?.to_ne_bytes();
            let gateway = Ipv4Addr::from(gateway);
            (!gateway.is_unspecified()).then_some((metric.parse::<u32>().ok()?, gateway))
        })
        .collect();
    gateways.sort_by_key(|(metric, _)| *metric);
    gateways.into_iter().map(|(_, gateway)| gateway).collect()
}

fn known_now(gateways: &[Ipv4Addr]) -> Vec<String> {
    known(
        gateways,
        &fs::read_to_string(NEIGHBOURS).unwrap_or_default(),
    )
}

/// The addresses of the hardware of those that this table of the kernel has.
fn known(gateways: &[Ipv4Addr], neighbours: &str) -> Vec<String> {
    let of = |gateway: &Ipv4Addr| {
        let gateway = gateway.to_string();
        neighbours.lines().skip(1).find_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let [address, _, _, hardware, ..] = fields[..] else {
                return None;
            };
            // One that did not answer has zeros.
            let is_known = hardware.bytes().any(|byte| !matches!(byte, b'0' | b':'));
            (address == gateway && is_known).then(|| hardware.to_owned())
        })
    };
    gateways.iter().filter_map(of).collect()
}

#[cfg(all(test, target_endian = "little"))]
mod tests {
    use super::*;

    const ROUTES: &str = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
usb0\t00000000\tC90FA8C0\t0003\t0\t0\t2048\t00000000\t0\t0\t0
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
";

    #[test]
    fn the_router_that_is_used_comes_first() {
        let gateways = gateways(ROUTES);
        let expected = [[192, 168, 1, 1], [192, 168, 15, 201]].map(Ipv4Addr::from);
        assert_eq!(gateways, expected);
        let neighbours = "\
IP address       HW type     Flags       HW address            Mask     Device
192.168.1.10     0x1         0x2         02:00:00:00:00:10     *        wlan0
192.168.15.201   0x1         0x0         00:00:00:00:00:00     *        usb0
192.168.1.1      0x1         0x2         02:00:00:00:00:01     *        wlan0
";
        assert_eq!(known(&gateways, neighbours), ["02:00:00:00:00:01"]);
        assert!(known(&gateways, "").is_empty());
    }
}

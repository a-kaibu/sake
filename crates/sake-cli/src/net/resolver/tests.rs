use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_server_the_guest_cannot_reach_gets_a_stand_in(last in 1u8..255, v6: bool, port: u16) {
        let real = if v6 { IpAddr::V6(Ipv6Addr::LOCALHOST) } else { IpAddr::V4(Ipv4Addr::new(127, 0, 0, last)) };
        let (guest, alias) = resolver(&format!("# c\nnameserver {real}\nnameserver 192.0.2.{last}\nnameserver {real}\noptions ndots:1\n"));
        prop_assert_eq!(guest, format!("# c\nnameserver 10.0.2.3\nnameserver 192.0.2.{last}\noptions ndots:1\n"));
        let stand_in = Endpoint { address: [10, 0, 2, 3], port: 53 };
        prop_assert_eq!(alias.outward(stand_in), SocketAddr::new(real, 53));
        prop_assert_eq!(alias.inward(SocketAddr::new(real, 53)), Some(stand_in));
        // (DNS の他の port と、他の番地はそのまま)
        let other = Endpoint { address: [192, 0, 2, last], port };
        let there = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, last)), port);
        prop_assert_eq!(alias.outward(other), there);
        prop_assert_eq!(alias.inward(there), Some(other));
    }

    #[test]
    fn reachable_servers_stay(first in 1u8..255, second in 1u8..255) {
        let host = format!("search example.test\nnameserver 192.0.2.{first}\nnameserver 198.51.100.{second}\n");
        prop_assert_eq!(resolver(&host), (host.clone(), Alias::default()));
    }
}

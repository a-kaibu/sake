//! Windows の protocol ファイル (`drivers/etc/protocol`) の名前と番号 (Windows の CI の実機で全ての番号を引いた)。

/// 名前 (初めが正式な名前) と番号。
pub const PROTOCOLS: &[(&[&str], u8)] = &[
    (&["ip", "IP"], 0),
    (&["icmp", "ICMP"], 1),
    (&["ggp", "GGP"], 3),
    (&["tcp", "TCP"], 6),
    (&["egp", "EGP"], 8),
    (&["pup", "PUP"], 12),
    (&["udp", "UDP"], 17),
    (&["hmp", "HMP"], 20),
    (&["xns-idp", "XNS-IDP"], 22),
    (&["rdp", "RDP"], 27),
    (&["ipv6", "IPv6"], 41),
    (&["ipv6-route", "IPv6-Route"], 43),
    (&["ipv6-frag", "IPv6-Frag"], 44),
    (&["esp", "ESP"], 50),
    (&["ah", "AH"], 51),
    (&["ipv6-icmp", "IPv6-ICMP"], 58),
    (&["ipv6-nonxt", "IPv6-NoNxt"], 59),
    (&["ipv6-opts", "IPv6-Opts"], 60),
    (&["rvd", "RVD"], 66),
];

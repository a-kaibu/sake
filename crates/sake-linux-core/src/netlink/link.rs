//! 口の一覧 (`RTM_GETLINK`)。属性の並びは Linux 6.8 の `rtnl_fill_ifinfo` の順で、値は本物のループバックで測った。

use super::{Asking, Interface, Link, MULTI, attribute, message, nest, word};

/// `NLA_F_NESTED`。
const NESTED: u16 = 0x8000;
/// `RTM_NEWLINK`。
const NEW_LINK: u16 = 16;
/// `IFF_UP | IFF_LOOPBACK | IFF_RUNNING | IFF_LOWER_UP`。
const LOOPBACK_FLAGS: u32 = 0x1_0049;
/// `IFF_UP | IFF_POINTOPOINT | IFF_RUNNING | IFF_NOARP | IFF_LOWER_UP`。
const POINT_FLAGS: u32 = 0x1_00D1;
/// IPv4 の口ごとの設定 (`IFLA_INET_CONF`) の、何も変えていない機械の値。
const CONFIGURATION: [u32; 33] = [0, 0, 0, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 10_000, 1_000, 0, 0, 0, 0, 1];

/// 口の伝文の本体 (`ifinfomsg` と属性)。
fn body(interface: &Interface) -> Vec<u8> {
    let (kind, flags, mtu) = match interface.link {
        // (`ARPHRD_LOOPBACK`)
        Link::Loopback => (772u16, LOOPBACK_FLAGS, 65_536),
        // (`ARPHRD_NONE`: 番地の層を持たない口)
        Link::Point => (0xFFFE, POINT_FLAGS, 1_500),
    };
    let mut body = vec![0, 0];
    body.extend_from_slice(&kind.to_le_bytes());
    body.extend_from_slice(&interface.index.to_le_bytes());
    body.extend_from_slice(&flags.to_le_bytes());
    body.extend_from_slice(&[0; 4]);
    attribute(&mut body, 3, &[interface.name.as_bytes(), &[0]].concat());
    word(&mut body, 13, 1_000);
    // (`IFLA_OPERSTATE` は分からない (0)、`IFLA_LINKMODE` は既定)
    attribute(&mut body, 16, &[0]);
    attribute(&mut body, 17, &[0]);
    word(&mut body, 4, mtu);
    // 最小と最大の MTU、群、無差別、全マルチキャスト。
    for kind in [50, 51, 27, 30, 61] {
        word(&mut body, kind, 0);
    }
    // 送る列の数、GSO の区切りの数と大きさ、GRO の大きさ、IPv4 の GSO と GRO、TSO の大きさと区切りの数、受ける列の数。
    for (kind, value) in [(31, 1), (40, 0xFFFF), (41, 0x1_0000), (58, 0x1_0000), (63, 0x1_0000), (64, 0x1_0000), (59, 0x7_FFF8), (60, 0xFFFF), (32, 1)] {
        word(&mut body, kind, value);
    }
    attribute(&mut body, 33, &[1]);
    attribute(&mut body, 6, b"noqueue\0");
    // 線の状態が変わった数 (合わせて、上がった、下がった)。
    for kind in [35, 47, 48] {
        word(&mut body, kind, 0);
    }
    attribute(&mut body, 39, &[0]);
    // (`IFLA_MAP`)
    attribute(&mut body, 14, &[0; 32]);
    match interface.link {
        Link::Loopback => {
            attribute(&mut body, 1, &[0; 6]);
            attribute(&mut body, 2, &[0; 6]);
        }
        Link::Point => {}
    }
    // 64 ビットと 32 ビットの通信の数え上げ (`rtnl_link_stats64`、`rtnl_link_stats`)。
    attribute(&mut body, 23, &[0; 200]);
    attribute(&mut body, 7, &[0; 96]);
    // (`IFLA_XDP`: 何も付いていない)
    nest(&mut body, 43, |xdp| attribute(xdp, 2, &[0]));
    // (`IFLA_AF_SPEC` の `AF_INET` の設定)
    nest(&mut body, 26, |families| {
        nest(families, 2, |inet| attribute(inet, 1, &CONFIGURATION.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<u8>>()));
    });
    // (`IFLA_DEVLINK_PORT` と `IFLA_DPLL_PIN` は、入れ子の印の付いた空の入れ物)
    attribute(&mut body, NESTED | 0x3E, &[]);
    attribute(&mut body, NESTED | 0x41, &[]);
    body
}

/// 口の一覧の伝文を並べたもの。
pub(super) fn listed(interfaces: &[Interface], asked: Asking) -> Vec<u8> {
    let mut listed = Vec::new();
    for interface in interfaces {
        message(&mut listed, NEW_LINK, MULTI, asked, &body(interface));
    }
    listed
}

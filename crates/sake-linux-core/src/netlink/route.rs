//! 経路の一覧 (`RTM_GETROUTE`) と、経路の規則の一覧 (`RTM_GETRULE`)。並びは本物のループバックだけの機械で測った。

use super::{Asking, Interface, Link, MULTI, attribute, message, word};

/// `RTM_NEWROUTE`。
const NEW_ROUTE: u16 = 24;
/// `RTM_NEWRULE`。
const NEW_RULE: u16 = 32;
/// `RT_TABLE_LOCAL`。
const LOCAL_TABLE: u8 = 255;
/// `RT_SCOPE_HOST`。
const HOST: u8 = 254;
/// `RT_SCOPE_LINK`。
const ON_LINK: u8 = 253;
/// `RTN_LOCAL`。
const LOCAL: u8 = 2;
/// `RTN_BROADCAST`。
const BROADCAST: u8 = 3;

/// 手元の表の経路の一つ。
struct Route {
    to: [u8; 4],
    prefix: u8,
    scope: u8,
    kind: u8,
}

/// 経路の伝文を足す。出る口は `interface`、送り元は口の番地。
fn route(listed: &mut Vec<u8>, asked: Asking, interface: &Interface, Route { to, prefix, scope, kind }: &Route) {
    // (家族は AF_INET、作り手はカーネル (2))
    let mut body = vec![2, *prefix, 0, 0, LOCAL_TABLE, 2, *scope, *kind, 0, 0, 0, 0];
    word(&mut body, 15, LOCAL_TABLE.into());
    attribute(&mut body, 1, to);
    attribute(&mut body, 7, &interface.address);
    word(&mut body, 4, interface.index);
    message(listed, NEW_ROUTE, MULTI, asked, &body);
}

/// 経路の一覧: 口の番地を持つと Linux が手元の表に作る経路。
pub(super) fn routes(interfaces: &[Interface], asked: Asking) -> Vec<u8> {
    let mut listed = Vec::new();
    for interface in interfaces {
        match interface.link {
            Link::Loopback => {
                for entry in [
                    Route { to: [127, 0, 0, 0], prefix: 8, scope: HOST, kind: LOCAL },
                    Route { to: interface.address, prefix: 32, scope: HOST, kind: LOCAL },
                    Route { to: [127, 255, 255, 255], prefix: 32, scope: ON_LINK, kind: BROADCAST },
                ] {
                    route(&mut listed, asked, interface, &entry);
                }
            }
            Link::Point => route(&mut listed, asked, interface, &Route { to: interface.address, prefix: 32, scope: HOST, kind: LOCAL }),
        }
    }
    listed
}

/// 経路の規則の一覧: 手元 (優先 0)・主 (32766)・既定 (32767) の表を順に見る。
pub(super) fn rules(asked: Asking) -> Vec<u8> {
    let mut listed = Vec::new();
    for (table, priority) in [(LOCAL_TABLE, None), (254, Some(32_766)), (253, Some(32_767))] {
        // (家族は AF_INET、することは表を引く (1))
        let mut body = vec![2, 0, 0, 0, table, 0, 0, 1, 0, 0, 0, 0];
        word(&mut body, 15, table.into());
        // (`FRA_SUPPRESS_PREFIXLEN` は無し、`FRA_PROTOCOL` はカーネル)
        word(&mut body, 14, u32::MAX);
        attribute(&mut body, 21, &[2]);
        if let Some(priority) = priority {
            word(&mut body, 6, priority);
        }
        message(&mut listed, NEW_RULE, MULTI, asked, &body);
    }
    listed
}

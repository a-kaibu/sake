//! ws2_32 の名前の表: services ファイルの口と、プロトコルの番号 (`getservby*`・`getprotoby*`)。
//!
//! Windows 実機 (guest/netservices.golden) の全ての port と番号を引いた表。名前と別名と手順は大文字と小文字を区別しない。手順を
//! 指定しない (NULL か空の文字列の) 引き方は、ファイルで先の行が答える (3702 だけ udp が先)。

pub mod calls;
mod layout;
mod protocols;
mod services;
#[cfg(test)]
mod tests;

pub use layout::{Record, encoded};
pub use protocols::PROTOCOLS;
pub use services::SERVICES;

/// services ファイルの口の運び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uses {
    /// tcp の行だけ。
    Tcp,
    /// udp の行だけ。
    Udp,
    /// tcp の行の後に udp の行。
    Both,
    /// udp の行の後に tcp の行。
    UdpFirst,
}

/// 手順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    /// "tcp"。
    Tcp,
    /// "udp"。
    Udp,
}

impl Protocol {
    /// 答えに書く名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Protocol::Tcp => "tcp",
            Protocol::Udp => "udp",
        }
    }
}

impl Uses {
    /// 引き方の手順 `asked` (無ければ NULL) で、この口が答える手順。
    #[must_use]
    pub fn answers(self, asked: Option<&[u8]>) -> Option<Protocol> {
        let Some(text) = asked.filter(|text| !text.is_empty()) else {
            return Some(match self {
                Uses::Tcp | Uses::Both => Protocol::Tcp,
                Uses::Udp | Uses::UdpFirst => Protocol::Udp,
            });
        };
        let asked = if text.eq_ignore_ascii_case(b"tcp") {
            Protocol::Tcp
        } else if text.eq_ignore_ascii_case(b"udp") {
            Protocol::Udp
        } else {
            return None;
        };
        let has = match self {
            Uses::Tcp => asked == Protocol::Tcp,
            Uses::Udp => asked == Protocol::Udp,
            Uses::Both | Uses::UdpFirst => true,
        };
        has.then_some(asked)
    }
}

/// 引いた口: 名前 (初めが正式な名前) と port と手順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service {
    /// 名前と別名。
    pub names: &'static [&'static str],
    /// port。
    pub port: u16,
    /// 手順。
    pub protocol: Protocol,
}

/// `names` のどれかが、大文字と小文字を区別せず `name` か。
fn is_named(names: &[&str], name: &[u8]) -> bool {
    for one in names {
        if one.as_bytes().eq_ignore_ascii_case(name) {
            return true;
        }
    }
    false
}

/// 名前か別名 `name` の口 (`getservbyname`)。
///
/// # 契約
/// - 後: 名前か別名が合い、手順の合う初めの行 @test(sake-net-core netdb::tests::a_service_is_found_by_any_of_its_names)
#[must_use]
pub fn service_named(name: &[u8], asked: Option<&[u8]>) -> Option<Service> {
    for &(names, port, uses) in SERVICES {
        if is_named(names, name)
            && let Some(protocol) = uses.answers(asked)
        {
            return Some(Service { names, port, protocol });
        }
    }
    None
}

/// port `port` の口 (`getservbyport`)。
///
/// # 契約
/// - 後: port と手順の合う初めの行 @test(sake-net-core netdb::tests::a_port_answers_its_first_line)
#[must_use]
pub fn service_at(port: u16, asked: Option<&[u8]>) -> Option<Service> {
    for &(names, at, uses) in SERVICES {
        if at == port
            && let Some(protocol) = uses.answers(asked)
        {
            return Some(Service { names, port, protocol });
        }
    }
    None
}

/// 名前か別名 `name` の手順の番号の行 (`getprotobyname`)。
///
/// # 契約
/// - 後: 名前か別名が合う行 @test(sake-net-core netdb::tests::a_protocol_is_found_both_ways)
#[must_use]
pub fn protocol_named(name: &[u8]) -> Option<(&'static [&'static str], u8)> {
    for &(names, number) in PROTOCOLS {
        if is_named(names, name) {
            return Some((names, number));
        }
    }
    None
}

/// 番号 `number` の行 (`getprotobynumber`)。
///
/// # 契約
/// - 後: 番号の全ての 32 ビットが合う行 @test(sake-net-core netdb::tests::a_protocol_is_found_both_ways)
#[must_use]
pub fn protocol_numbered(number: u32) -> Option<(&'static [&'static str], u8)> {
    for &(names, one) in PROTOCOLS {
        if u32::from(one) == number {
            return Some((names, one));
        }
    }
    None
}

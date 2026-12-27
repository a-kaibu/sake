//! `/proc/net` の表の内容。`tcp`・`udp`・`unix` は開いているソケットが並び、`raw` は作れないので見出しだけ。

use sake_net_core::inet::{Endpoint, InternetRow, InternetState};

use crate::socket::Kind;

/// `tcp` の見出し (`tcp4_seq_show`)。
const TCP: &[u8] = b"  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     \n";
/// `udp` の見出し (`udp4_seq_show`)。
const UDP: &[u8] = b"   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops            \n";
/// `raw` の見出し (`raw_seq_show`)。
pub const RAW: &[u8] = b"  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n";
/// `dev` の見出し (`dev_seq_show`)。
const DEVICES: &[u8] = b"Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n";
/// 数え上げが全部 0 の行の、名前の後ろ (`dev_seq_printf_stats` の欄の幅)。
const SILENT: &str = ":       0       0    0    0    0     0          0         0        0       0    0    0    0     0       0          0\n";

/// `/proc/net/dev`: 口ごとの通信の数え上げ。sake は口の通信を数えないので、どれも 0。
///
/// # 契約
/// - 後: 見出しの 2 行の後に、名前を 6 桁に右へ寄せた口ごとの行 @test(sake-linux-core net::tests::every_interface_has_a_line)
#[must_use]
pub fn devices<'a>(names: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut told = DEVICES.to_vec();
    for name in names {
        told.extend_from_slice(format!("{name:>6}{SILENT}").as_bytes());
    }
    told
}

/// `route` の見出し (`fib_route_seq_show`)。行は 127 文字まで空白で埋める。
pub const ROUTES: &[u8] = b"Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT                                                       \n";
/// `unix` の見出し (`unix_seq_show`)。
const LOCAL: &[u8] = b"Num       RefCount Protocol Flags    Type St Inode Path\n";

/// ソケットのつながり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// つながったことが無い。
    Alone,
    /// 相手がいる。
    Joined,
    /// 相手が閉じた。
    Cut,
    /// 伝文のソケット。
    Message {
        /// 相手にしているソケットの数。
        referrers: usize,
        /// 接続済みか。
        established: bool,
    },
}

/// `unix` の一行になるソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    /// 種類。
    pub kind: Kind,
    /// inode 番号。
    pub inode: u64,
    /// つながり。
    pub link: Link,
    /// 待ち受けているか。
    pub listening: bool,
    /// `sockaddr_un` の種類より後ろの名前。無ければ空。
    pub name: &'a [u8],
}

/// 行の名前の欄。ファイルの無い名前は、0 を `@` にして示す。
fn named(name: &[u8]) -> Vec<u8> {
    let mut field = Vec::new();
    let Some((&first, rest)) = name.split_first() else { return field };
    field.push(b' ');
    if first == 0 {
        field.push(b'@');
        for &byte in rest {
            field.push(if byte == 0 { b'@' } else { byte });
        }
    } else {
        for &byte in name {
            if byte == 0 {
                break;
            }
            field.push(byte);
        }
    }
    field
}

/// `unix` の内容。
///
/// # 契約
/// - 後: 見出しと、ソケットごとの一行。番地は伏せ (`%pK`)、参照は相手がいれば 3 で他は 2、状態はつながったことが無ければ 01 で他は 03。伝文のソケットの参照は 2 と相手にしているソケットの数 @test(sake-linux-core net::tests::each_socket_has_a_line) @test(processes_behave_like_linux)
#[must_use]
pub fn local(sockets: &[Row<'_>]) -> Vec<u8> {
    let mut text = LOCAL.to_vec();
    for &Row { kind, inode, link, listening, name } in sockets {
        let kind: u16 = match kind {
            Kind::Stream => 1,
            Kind::Datagram => 2,
            Kind::Packet => 5,
        };
        let (held, state): (usize, u8) = match link {
            Link::Alone => (2, 1),
            // (受け付けを待つ側は、番号が無く、状態は 02)
            Link::Joined if inode == 0 => (3, 2),
            Link::Joined => (3, 3),
            Link::Cut => (2, 3),
            Link::Message { referrers, established } => (referrers.saturating_add(2), if established { 3 } else { 1 }),
        };
        let flags: u32 = if listening { 0x1_0000 } else { 0 };
        text.extend_from_slice(format!("0000000000000000: {held:08X} 00000000 {flags:08X} {kind:04X} {state:02X} {inode:5}").as_bytes());
        text.extend(named(name));
        text.push(b'\n');
    }
    text
}

/// 番地と port の欄。番地は網の順の 4 byte を機械の順に読んだ数。
fn field(Endpoint { address, port }: Endpoint) -> String {
    format!("{:08X}:{port:04X}", u32::from_le_bytes(address))
}

/// 状態の番号 (`include/net/tcp_states.h`)。
const fn numbered(state: InternetState) -> u8 {
    match state {
        InternetState::Established => 1,
        InternetState::SynSent => 2,
        InternetState::FinWait2 => 5,
        InternetState::TimeWait => 6,
        InternetState::Closed => 7,
        InternetState::CloseWait => 8,
        InternetState::Listening => 10,
    }
}

/// 行を空白で `width` まで伸ばして改行で終える。
fn padded(text: &mut Vec<u8>, mut line: String, width: usize) {
    while line.len() < width {
        line.push(' ');
    }
    text.extend_from_slice(line.as_bytes());
    text.push(b'\n');
}

/// `tcp` の内容。
///
/// # 契約
/// - 後: 見出しと、並びの順の番号を持つ行。閉じた後に残る接続は利用者も inode 番号も 0 で、消えるまでの時間 (100 分の 1 秒) を持つ @test(sake-linux-core net::tests::each_connection_has_a_line) @test(processes_behave_like_linux)
#[must_use]
pub fn tcp(rows: &[InternetRow]) -> Vec<u8> {
    let mut text = TCP.to_vec();
    for (number, &InternetRow { local, remote, state, received, user, inode, dropped: _, remaining }) in rows.iter().enumerate() {
        let head = format!("{number:4}: {} {} {:02X} {:08X}:{received:08X}", field(local), field(remote), numbered(state), 0);
        let line = if remaining > 0 {
            format!("{head} 03:{:08X} {:08X} {:5} {:8} 0 3 0000000000000000", remaining.saturating_mul(100), 0, 0, 0)
        } else {
            // (再送の時計は、返事を待つ接続だけが持つ)
            let (timer, expires, tail) = match state {
                InternetState::Listening => (0, 0, "100 0 0 10 0"),
                InternetState::SynSent => (1, 100, "100 0 0 10 -1"),
                InternetState::Established | InternetState::FinWait2 | InternetState::TimeWait | InternetState::Closed | InternetState::CloseWait => (0, 0, "20 4 30 10 -1"),
            };
            let held: u8 = if state == InternetState::Listening && received > 0 { 2 } else { 1 };
            format!("{head} {timer:02X}:{expires:08X} {:08X} {user:5} {:8} {inode} {held} 0000000000000000 {tail}", 0, 0)
        };
        padded(&mut text, line, 149);
    }
    text
}

/// `udp` の内容。
///
/// # 契約
/// - 後: 見出しと、ソケットごとの一行。受け口の占める大きさと、捨てた数を持つ @test(sake-linux-core net::tests::each_connection_has_a_line) @test(processes_behave_like_linux)
#[must_use]
pub fn udp(rows: &[InternetRow]) -> Vec<u8> {
    let mut text = UDP.to_vec();
    for (number, &InternetRow { local, remote, state, received, user, inode, dropped, remaining: _ }) in rows.iter().enumerate() {
        let line = format!("{number:5}: {} {} {:02X} {:08X}:{received:08X} 00:00000000 {:08X} {user:5} {:8} {inode} 2 0000000000000000 {dropped}", field(local), field(remote), numbered(state), 0, 0, 0);
        padded(&mut text, line, 127);
    }
    text
}

#[cfg(test)]
mod tests;

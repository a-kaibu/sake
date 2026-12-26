//! `/proc/net` の表の内容。IPv4 のソケットはまだ作れないので `tcp`・`udp`・`raw` は見出しだけで、`unix` は開いているソケットが並ぶ。

use crate::socket::Kind;

/// `tcp` の見出し (`tcp4_seq_show`)。
pub const TCP: &[u8] = b"  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     \n";
/// `udp` の見出し (`udp4_seq_show`)。
pub const UDP: &[u8] = b"   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops            \n";
/// `raw` の見出し (`raw_seq_show`)。
pub const RAW: &[u8] = b"  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n";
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
///
/// 篩型で絞らない: 並びはどれでも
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

#[cfg(test)]
mod tests;

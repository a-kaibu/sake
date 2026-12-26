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
}

/// `unix` の内容。`sockets` はソケットの種類と inode 番号とつながり。
///
/// # 契約
/// - 後: 見出しと、ソケットごとの一行。番地は伏せ (`%pK`)、参照は相手がいれば 3 で他は 2、状態はつながったことが無ければ 01 で他は 03 @test(sake-linux-core net::tests::each_socket_has_a_line) @test(processes_behave_like_linux)
///
/// 篩型で絞らない: 並びはどれでも
#[must_use]
pub fn local(sockets: &[(Kind, u64, Link)]) -> Vec<u8> {
    let mut text = LOCAL.to_vec();
    for &(kind, inode, link) in sockets {
        let kind: u16 = match kind {
            Kind::Stream => 1,
            Kind::Datagram => 2,
            Kind::Packet => 5,
        };
        let (held, state): (u8, u8) = match link {
            Link::Alone => (2, 1),
            Link::Joined => (3, 3),
            Link::Cut => (2, 3),
        };
        text.extend_from_slice(format!("0000000000000000: {held:08X} 00000000 00000000 {kind:04X} {state:02X} {inode:5}\n").as_bytes());
    }
    text
}

#[cfg(test)]
mod tests;

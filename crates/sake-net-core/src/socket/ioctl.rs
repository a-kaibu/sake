//! `WSAIoctl` の命令ごとの答え。Windows 実機 (guest/wsaioctl.golden) で測った規則で、エラーのときに書いたバイト数を 0 にするか
//! 触らないかは命令で違う。

/// FIONBIO。
pub const FIONBIO: u32 = 0x8004_667E;
/// FIONREAD。
pub const FIONREAD: u32 = 0x4004_667F;
/// SIOCATMARK。
pub const SIOCATMARK: u32 = 0x4004_7307;
/// SIO_KEEPALIVE_VALS。
pub const KEEPALIVE_VALS: u32 = 0x9800_0004;
/// SIO_UDP_CONNRESET。
pub const UDP_CONNRESET: u32 = 0x9800_000C;
/// SIO_UDP_NETRESET。
pub const UDP_NETRESET: u32 = 0x9800_000F;
/// SIO_BASE_HANDLE と SIO_BSP_HANDLE の類。
pub const HANDLES: [u32; 4] = [0x4800_0022, 0x4800_001B, 0x4800_001C, 0x4800_001D];
/// SIO_IDEAL_SEND_BACKLOG_QUERY。
pub const SEND_BACKLOG: u32 = 0x4004_747B;
/// SIO_LOOPBACK_FAST_PATH。
pub const FAST_PATH: u32 = 0x9800_0010;
/// SIO_TCP_SET_ACK_FREQUENCY。
pub const ACK_FREQUENCY: u32 = 0x9800_0017;
/// SIO_ENABLE_CIRCULAR_QUEUEING。
pub const CIRCULAR_QUEUEING: u32 = 0x2800_0002;
/// SIO_GET_EXTENSION_FUNCTION_POINTER。
pub const EXTENSION_FUNCTION: u32 = 0xC800_0006;
/// SIO_ROUTING_INTERFACE_QUERY。
pub const ROUTING_INTERFACE: u32 = 0xC800_0014;

/// 接続した TCP の送り残しの目安。
pub const IDEAL_BACKLOG: u32 = 0x1_0000;

/// 命令を出したソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 繋がっていない TCP (作り立て・待ち受け)。
    Unconnected,
    /// 繋がった TCP。
    Connected,
    /// UDP。
    Datagram,
}

/// 呼び出しの入れ物。渡さない入れ物は長さ 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffers {
    /// 入力の長さ。
    pub input: u32,
    /// 出力の長さ。
    pub output: u32,
    /// ソケット (ポインタ) の幅のバイト数。
    pub pointer: u32,
}

/// 断るエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// WSAEFAULT。
    Buffer,
    /// WSAEINVAL。
    Invalid,
    /// WSAEOPNOTSUPP。
    NotSupported,
    /// WSAENOTCONN。
    NotConnected,
}

/// 断るときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// エラー。
    pub fault: Fault,
    /// 書いたバイト数の置き場に書く値。`None` は触らない。
    pub returned: Option<u32>,
}

/// 命令のすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 入力の語で待たないかを決め、0 バイト。
    Nonblocking,
    /// 読んでいない長さを 4 バイト書く。
    Available,
    /// 緊急のデータが待っていないこと (TRUE) を 4 バイト書く。
    AtMark,
    /// 何も変えずに 0 バイト (書いたバイト数は 0)。
    Accept,
    /// 何も変えずに成功し、書いたバイト数は触らない。
    Keep,
    /// 入力の先頭で、届かない伝文の知らせを受けるかを決める。書いたバイト数は触らない。
    ConnectionReset,
    /// ソケットのハンドルを書く。
    Handle,
    /// [`IDEAL_BACKLOG`] を 4 バイト書く。
    Backlog,
    /// 入力の宛先へ送るときの番地を書く。
    Route,
    /// 入力の GUID の関数の番地を書く。
    Extension,
}

const fn refuse(fault: Fault, returned: Option<u32>) -> Result<Action, Refused> {
    Err(Refused { fault, returned })
}

/// `action`。入力が `needed` バイトに足りなければ WSAEFAULT。
const fn with_input(buffers: Buffers, needed: u32, returned: Option<u32>, action: Action) -> Result<Action, Refused> {
    if buffers.input < needed { refuse(Fault::Buffer, returned) } else { Ok(action) }
}

/// `action`。出力が `needed` バイトに足りなければ WSAEFAULT。
const fn with_output(buffers: Buffers, needed: u32, action: Action) -> Result<Action, Refused> {
    if buffers.output < needed { refuse(Fault::Buffer, None) } else { Ok(action) }
}

/// 命令 `code` の答え。測っていない命令は `None`。
///
/// # 契約
/// - 拒む: 足りない入れ物と、ソケットの種類に合わない命令は [`Refused`]
/// - 後: 入力を読む行いは入力が、出力を書く行いは出力が足りる @test(sake-net-core socket::ioctl_tests::actions_fit_their_buffers)
///   @test(sake::guests wsaioctl::the_default_host_matches_windows)
#[must_use]
pub const fn decide(code: u32, role: Role, buffers: Buffers) -> Option<Result<Action, Refused>> {
    let datagram = matches!(role, Role::Datagram);
    Some(match code {
        FIONBIO => with_input(buffers, 4, None, Action::Nonblocking),
        FIONREAD => with_output(buffers, 4, Action::Available),
        SIOCATMARK if datagram && buffers.output >= 4 => refuse(Fault::Invalid, None),
        SIOCATMARK => with_output(buffers, 4, Action::AtMark),
        KEEPALIVE_VALS if datagram => refuse(Fault::NotSupported, Some(0)),
        KEEPALIVE_VALS => with_input(buffers, 12, Some(0), Action::Accept),
        UDP_CONNRESET | UDP_NETRESET if buffers.input == 0 => refuse(Fault::Buffer, None),
        UDP_CONNRESET | UDP_NETRESET if !datagram => refuse(Fault::Invalid, None),
        UDP_CONNRESET => Ok(Action::ConnectionReset),
        UDP_NETRESET => Ok(Action::Keep),
        0x4800_0022 | 0x4800_001B | 0x4800_001C | 0x4800_001D => with_output(buffers, buffers.pointer, Action::Handle),
        SEND_BACKLOG if buffers.input > 0 => refuse(Fault::Invalid, Some(0)),
        SEND_BACKLOG => match role {
            Role::Unconnected => refuse(Fault::NotConnected, Some(0)),
            Role::Datagram => refuse(Fault::NotSupported, Some(0)),
            Role::Connected if buffers.output < 4 => refuse(Fault::Buffer, Some(0)),
            Role::Connected => Ok(Action::Backlog),
        },
        FAST_PATH if !matches!(role, Role::Unconnected) => refuse(Fault::NotSupported, Some(0)),
        ACK_FREQUENCY if datagram => refuse(Fault::NotSupported, Some(0)),
        FAST_PATH | ACK_FREQUENCY => with_input(buffers, 1, Some(0), Action::Accept),
        CIRCULAR_QUEUEING if !datagram => refuse(Fault::Invalid, None),
        CIRCULAR_QUEUEING => Ok(Action::Keep),
        EXTENSION_FUNCTION if buffers.input < 16 || buffers.output < buffers.pointer => refuse(Fault::Buffer, None),
        EXTENSION_FUNCTION => Ok(Action::Extension),
        ROUTING_INTERFACE if buffers.input < 16 => refuse(Fault::Invalid, None),
        ROUTING_INTERFACE => Ok(Action::Route),
        _ => return None,
    })
}

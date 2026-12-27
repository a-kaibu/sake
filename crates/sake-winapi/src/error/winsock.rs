//! ソケットのエラーの番号 (WSA)。

use super::WinError;

impl WinError {
    /// WSAEFAULT (guest/sockend.golden の nodelay.set_null、NULL の文字列の inet_addr。guest/netaddr.golden の null)。
    pub const WSA_FAULT: WinError = WinError(10014);
    /// WSAEINTR (10004)。
    pub const WSA_INTERRUPTED: WinError = WinError(10004);
    /// WSAEWOULDBLOCK (10035)。
    pub const WSA_WOULD_BLOCK: WinError = WinError(10035);
    /// WSAEALREADY (10037)。
    pub const WSA_ALREADY: WinError = WinError(10037);
    /// WSAECONNABORTED (10053)。
    pub const WSA_CONNECTION_ABORTED: WinError = WinError(10053);
    /// WSAECONNRESET (10054)。
    pub const WSA_CONNECTION_RESET: WinError = WinError(10054);
    /// WSAEISCONN (10056)。
    pub const WSA_IS_CONNECTED: WinError = WinError(10056);
    /// WSAESHUTDOWN (10058)。
    pub const WSA_SHUTDOWN: WinError = WinError(10058);
    /// WSANO_RECOVERY (guest/winaddr.golden の、長さや番地のある引き方)。
    pub const WSA_NO_RECOVERY: WinError = WinError(11003);
    /// WSANO_DATA。
    pub const WSA_NO_DATA: WinError = WinError(11004);
    /// WSATYPE_NOT_FOUND (guest/winaddr.golden の、無い口の名前)。
    pub const WSA_TYPE_NOT_FOUND: WinError = WinError(10109);
    /// WSAETIMEDOUT (10060。実機で返事の無い外の番地への connect、docs/measured/ws2_32.md)。
    pub const WSA_TIMED_OUT: WinError = WinError(10060);
    /// WSAECONNREFUSED (10061)。
    pub const WSA_CONNECTION_REFUSED: WinError = WinError(10061);
    /// ソケットの行き先への道が無い (guest/winoutside.golden)。
    pub const WSA_NETWORK_UNREACHABLE: WinError = WinError(10051);
    /// WSAEMSGSIZE (guest/winudp.golden の short)
    pub const WSA_MESSAGE_SIZE: WinError = WinError(10040);
    /// WSAEACCES (guest/winudp.golden の broadcast)
    pub const WSA_ACCESS: WinError = WinError(10013);
    /// WSAEINVAL (guest/sockopen.golden の unspecified)
    pub const WSA_INVALID: WinError = WinError(10022);
    /// WSAENOTSOCK (guest/sockend.golden の closed)
    pub const WSA_NOT_SOCKET: WinError = WinError(10038);
    /// WSAEPROTONOSUPPORT (guest/sockopen.golden の bad.protocol)
    pub const WSA_PROTOCOL_NOT_SUPPORTED: WinError = WinError(10043);
    /// WSAESOCKTNOSUPPORT (guest/sockopen.golden の bad.kind)
    pub const WSA_KIND_NOT_SUPPORTED: WinError = WinError(10044);
    /// WSAEAFNOSUPPORT (guest/sockopen.golden の bad.family)
    pub const WSA_FAMILY_NOT_SUPPORTED: WinError = WinError(10047);
    /// WSAEOPNOTSUPP (guest/winbind.golden の listen udp)
    pub const WSA_OPERATION_NOT_SUPPORTED: WinError = WinError(10045);
    /// WSAEADDRINUSE (guest/winbind.golden の second same)
    pub const WSA_ADDRESS_IN_USE: WinError = WinError(10048);
    /// WSAEADDRNOTAVAIL (guest/winbind.golden の not mine)
    pub const WSA_ADDRESS_NOT_AVAILABLE: WinError = WinError(10049);
    /// WSAENOTCONN (guest/sockopen.golden の peer)
    pub const WSA_NOT_CONNECTED: WinError = WinError(10057);
    /// WSANOTINITIALISED (WSAStartup の前か、全て WSACleanup した後の WSACleanup。guest/wsastart.golden)
    pub const WSA_NOT_INITIALISED: WinError = WinError(10093);
    /// WSAHOST_NOT_FOUND (誰も答えない名前の getaddrinfo、guest/netname.golden)
    pub const WSA_HOST_NOT_FOUND: WinError = WinError(11001);
}

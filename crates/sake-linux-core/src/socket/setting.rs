//! `getsockopt`・`setsockopt` の設定の番号の意味。

use super::{Level, TcpSetting};

/// 値を聞ける設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `SO_ERROR`。
    Error,
    /// `SO_TYPE`。
    Kind,
    /// `SO_DOMAIN`。
    Domain,
    /// `SO_PROTOCOL`。
    Protocol,
    /// `SO_ACCEPTCONN`。
    Listening,
    /// `SO_REUSEADDR`。
    Reuse,
    /// `SO_KEEPALIVE`。
    KeepAlive,
    /// `SO_REUSEPORT`。
    ReusePort,
    /// `IP_RECVERR`: 届かなかった知らせを、相手を決めていなくても受ける。
    Reports,
    /// `SO_PEERCRED`。
    Peer,
    /// TCP の階層の設定。
    Tcp(TcpSetting),
}

/// 設定の番号の意味。扱わない番号は `None`。
///
/// # 契約
/// - 後: 名前の番号は `SO_*` と `IP_*` の値 @test(sake-linux-core socket::tests::only_known_settings_are_read)
#[must_use]
pub const fn setting(level: Level, name: u32) -> Option<Setting> {
    match (level, name) {
        (Level::Socket, 2) => Some(Setting::Reuse),
        (Level::Socket, 9) => Some(Setting::KeepAlive),
        (Level::Socket, 15) => Some(Setting::ReusePort),
        (Level::Socket, 17) => Some(Setting::Peer),
        (Level::Socket, 3) => Some(Setting::Kind),
        (Level::Socket, 4) => Some(Setting::Error),
        (Level::Socket, 30) => Some(Setting::Listening),
        (Level::Socket, 38) => Some(Setting::Protocol),
        (Level::Socket, 39) => Some(Setting::Domain),
        (Level::Internet, 11) => Some(Setting::Reports),
        (Level::Tcp, _) => match TcpSetting::named(name) {
            Some(setting) => Some(Setting::Tcp(setting)),
            None => None,
        },
        _ => None,
    }
}

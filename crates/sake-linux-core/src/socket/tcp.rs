//! TCP の階層 (`IPPROTO_TCP`) の設定の番号と、受け付ける値。

use crate::errno::Errno;

/// 生きているかの確かめを始めるまでと、間隔の秒の上限 (`MAX_TCP_KEEPIDLE`・`MAX_TCP_KEEPINTVL`)。
const MOST_SECONDS: i32 = 32_767;
/// 確かめの回数の上限 (`MAX_TCP_KEEPCNT`)。
const MOST_PROBES: i32 = 127;

/// TCP の階層の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TcpSetting {
    /// `TCP_NODELAY`。
    NoDelay,
    /// `TCP_KEEPIDLE`。
    Idle,
    /// `TCP_KEEPINTVL`。
    Interval,
    /// `TCP_KEEPCNT`。
    Probes,
}

impl TcpSetting {
    /// 設定の番号 `name` の意味。扱わない番号は `None`。
    ///
    /// # 契約
    /// - 後: 番号は `TCP_*` の値 @test(sake-linux-core socket::tests::tcp_settings_accept_what_linux_accepts)
    #[must_use]
    pub const fn named(name: u32) -> Option<TcpSetting> {
        match name {
            1 => Some(TcpSetting::NoDelay),
            4 => Some(TcpSetting::Idle),
            5 => Some(TcpSetting::Interval),
            6 => Some(TcpSetting::Probes),
            _ => None,
        }
    }

    /// 呼び手の渡した `given` を置くときの値。
    ///
    /// # 契約
    /// - 拒む: 秒が 1 から 32767、回数が 1 から 127 に無ければ EINVAL
    /// - 後: `TCP_NODELAY` は 0 か 1 @test(sake-linux-core socket::tests::tcp_settings_accept_what_linux_accepts)
    pub fn accepted(self, given: i32) -> Result<u32, Errno> {
        let most = match self {
            TcpSetting::NoDelay => return Ok(u32::from(given != 0)),
            TcpSetting::Idle | TcpSetting::Interval => MOST_SECONDS,
            TcpSetting::Probes => MOST_PROBES,
        };
        u32::try_from(given).ok().filter(|_| (1..=most).contains(&given)).ok_or(Errno::Invalid)
    }
}

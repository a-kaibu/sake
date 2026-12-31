//! 接続が失敗した訳と、その最後のエラー。

use sake_net_core::inet::outbound::Distrust;
use sake_save::Save;
use sake_winapi::error::WinError;

/// 接続が失敗した訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Fault {
    Timeout,
    NameNotResolved,
    InvalidName,
    CannotConnect,
    /// TLS の相手を信じられない。
    Distrusted(Distrust),
    Aborted,
    BadResponse,
    Internal,
}

impl Fault {
    /// 最後のエラー。
    pub(super) const fn error(self) -> WinError {
        match self {
            Self::Timeout => WinError::code::<12002>(),
            Self::NameNotResolved => WinError::code::<12007>(),
            Self::InvalidName => WinError::code::<123>(),
            Self::CannotConnect | Self::Distrusted(Distrust::Handshake) => WinError::code::<12029>(),
            Self::Distrusted(Distrust::Issuer) => WinError::code::<12045>(),
            Self::Distrusted(Distrust::Date) => WinError::code::<12037>(),
            Self::Distrusted(Distrust::Name) => WinError::code::<12038>(),
            Self::Distrusted(Distrust::Garbled) => WinError::code::<12157>(),
            Self::Distrusted(Distrust::Usage) => WinError::code::<12169>(),
            Self::Aborted => WinError::code::<12030>(),
            Self::BadResponse => WinError::code::<12152>(),
            Self::Internal => WinError::code::<12004>(),
        }
    }
}

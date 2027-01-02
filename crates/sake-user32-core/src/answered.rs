//! 送ったメッセージの手続きの答えと、渡した中身の戻りの判断。

#[cfg(test)]
mod tests;

use crate::cases::User32Case;
use sake_save::Save;

/// 手続きの戻り値に求めること。違う答えは、Windows 実機の既定の処理と違うので扱わない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Expect {
    /// この値。
    Equals(u32),
    /// WM_NCACTIVATE の答え: 0 は変化を拒む。
    Activation,
    /// WM_QUERYOPEN の答え: 0 は元に戻すのを拒む。
    Opening,
}

impl Expect {
    /// 戻り値 `result` を受け入れるか。
    ///
    /// # Errors
    ///
    /// 求めた値でないか、拒む答え。
    pub const fn accept(self, result: u32) -> Result<(), User32Case> {
        match self {
            Expect::Equals(wanted) if result == wanted => Ok(()),
            Expect::Equals(_) => Err(User32Case::NonDefaultAnswer),
            Expect::Activation if result == 0 => Err(User32Case::NcActivateRefused),
            Expect::Opening if result == 0 => Err(User32Case::QueryOpenRefused),
            Expect::Activation | Expect::Opening => Ok(()),
        }
    }
}

/// 手続きが変えてはいけない中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fixed {
    /// WINDOWPOS。
    Pos,
    /// STYLESTRUCT。
    Style,
    /// 既定の処理が書いた後の UAHMEASUREMENUITEM。
    Measure,
    /// WM_GETTEXT が書いた後の入れ物。
    Text,
}

/// 渡した中身と、手続きが戻った後の中身。
#[derive(Clone, Copy, Debug)]
pub struct Contents<'a> {
    /// 渡した中身 (戻りで求める中身)。
    pub sent: &'a [u8],
    /// 戻った中身。読み戻せなければ無い。
    pub got: Option<&'a [u8]>,
}

impl Fixed {
    /// 中身が求めたままか。
    ///
    /// # Errors
    ///
    /// 手続きが書き換えたか、中身を読み戻せない。
    pub fn unchanged(self, Contents { sent, got }: Contents<'_>) -> Result<(), User32Case> {
        if got == Some(sent) {
            return Ok(());
        }
        Err(match self {
            Fixed::Pos => User32Case::WindowPosRewritten,
            Fixed::Style => User32Case::StyleStructRewritten,
            Fixed::Measure => User32Case::UahMeasureChanged,
            Fixed::Text => User32Case::NonDefaultAnswer,
        })
    }
}

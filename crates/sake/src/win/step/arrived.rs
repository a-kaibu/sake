//! 済んだ頼みから届いたもの。

use sake_winapi::wait::Woken;

use super::MessageAnswer;
use crate::end::End;
use crate::win::state;

/// 済んだ頼みから届いたもの。
#[derive(Clone, Copy, Debug)]
pub enum Arrived<'a> {
    /// 手続きの戻り: 結果と、渡した中身を読み戻したもの。
    Returned(u32, &'a [Vec<u8>]),
    /// 手続きが 32 ビットの値を符号で広げたものでない答えで戻った。受け取れるのは [`Arrived::long`] を読む頼みだけ。
    Long(u64, &'a [Vec<u8>]),
    /// 待ちの解け方。
    Woken(Woken),
}

impl Arrived<'_> {
    /// 番地の幅の手続きの結果 (32 ビットの結果は符号で広げる)。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub fn long(self) -> Result<u64, End> {
        match self {
            Self::Long(long, _) => Ok(long),
            Self::Returned(..) | Self::Woken(_) => self.result().map(|result| MessageAnswer::short(result).0),
        }
    }

    /// 手続きの結果。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub const fn result(self) -> Result<u32, End> {
        match self {
            Self::Returned(result, _) => Ok(result),
            Self::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Self::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}

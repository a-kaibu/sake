//! 済んだ頼みから届いたもの。

use sake_winapi::wait::Woken;
use sake_winfiles::whole::Unread;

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
    /// 頼んだファイルの全体の中身か、読めない訳。
    Whole(Result<&'a [u8], Unread>),
}

impl<'a> Arrived<'a> {
    /// 番地の幅の手続きの結果 (32 ビットの結果は符号で広げる)。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub fn long(self) -> Result<u64, End> {
        match self {
            Self::Long(long, _) => Ok(long),
            Self::Returned(..) | Self::Woken(_) | Self::Whole(_) => self.result().map(|result| MessageAnswer::short(result).0),
        }
    }

    /// 手続きの結果。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub fn result(self) -> Result<u32, End> {
        self.returned().map(|(result, _)| result)
    }

    /// 手続きの結果と、渡した中身を読み戻したもの。
    ///
    /// # Errors
    ///
    /// 手続きの戻りでない。
    pub const fn returned(self) -> Result<(u32, &'a [Vec<u8>]), End> {
        match self {
            Self::Returned(result, blocks) => Ok((result, blocks)),
            Self::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Self::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
            Self::Whole(_) => Err(state("手続きの戻りを待つ続きに、ファイルの中身が届いた")),
        }
    }

    /// 待ちの解け方。
    ///
    /// # Errors
    ///
    /// 待ちの解けた知らせでない。
    pub const fn woken(self) -> Result<Woken, End> {
        match self {
            Self::Woken(woken) => Ok(woken),
            Self::Returned(..) | Self::Long(..) => Err(state("待ちの続きに、手続きの戻りが届いた")),
            Self::Whole(_) => Err(state("待ちの続きに、ファイルの中身が届いた")),
        }
    }

    /// 頼んだファイルの全体の中身か、読めない訳。
    ///
    /// # Errors
    ///
    /// ファイルの中身でない。
    pub const fn whole(self) -> Result<Result<&'a [u8], Unread>, End> {
        match self {
            Self::Whole(whole) => Ok(whole),
            Self::Returned(..) | Self::Long(..) => Err(state("ファイルの中身を待つ続きに、手続きの戻りが届いた")),
            Self::Woken(_) => Err(state("ファイルの中身を待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}

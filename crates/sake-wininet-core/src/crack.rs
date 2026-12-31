//! `InternetCrackUrl` の URL の分解 (純な関数)。
//!
//! Windows 実機で測った規則 (guest/crackurl.golden) をそのまま書く。URL はバイトの並びで受け、W の関数は UTF-8 にしてから
//! 同じ規則を通す。ホスト・利用者・合言葉・ポートの `%XX` は、その場で戻して呼んだ側の URL を書き換える (フラグが無いとき)。

pub mod api;
mod escape;
mod file;
pub(crate) mod parse;
mod read;
mod write;

#[cfg(test)]
pub(crate) mod tests;

pub use escape::{in_place, lenient, strict};
pub use file::name as file_name;
pub use parse::{Cracked, Parsed, Piece, Refusal, crack};

/// 呼び出しの `dwFlags` の意味。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 0。呼んだ側の URL の中で戻し、ポインタはその中を指す。
    Plain,
    /// ICU_DECODE。バッファに写した道と付け足しを、その場で戻す (長さは戻す前のまま)。
    Decode,
    /// ICU_ESCAPE。道と付け足しを戻してから分ける。
    Escape,
}

/// ICU_DECODE。
const DECODE: u32 = 0x1000_0000;
/// ICU_ESCAPE。
const ESCAPE: u32 = 0x8000_0000;

impl Mode {
    /// `dwFlags` の値の意味。知らないビットがあれば `None`。
    ///
    /// # 契約
    /// - 後: ICU_ESCAPE があれば [`Mode::Escape`]、他に ICU_DECODE があれば [`Mode::Decode`] @test(the_flags_name_a_mode)
    #[must_use]
    pub(crate) const fn of(flags: u32) -> Option<Self> {
        match flags {
            0 => Some(Self::Plain),
            DECODE => Some(Self::Decode),
            _ if flags & !DECODE == ESCAPE => Some(Self::Escape),
            _ => None,
        }
    }
}

//! クラスとウィンドウの名前の引数の読み取り。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::{Encoding, Letters};
use sake_core::end::Case;
use sake_num::Clamped as _;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::User32Case;

/// 名前の読み取りの、終わりの 0 を含めた上限。
pub const NAME_LIMIT: usize = 256;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 名前の引数: HIWORD が 0 ならアトムの `Err`、他は 0 の前までのバイト。
///
/// # Errors
///
/// 読めなければ [`Halt::Fault`]、[`NAME_LIMIT`] を超えれば拒む。
///
/// # 契約
/// - 拒む: 終わりの 0 を含めて 256 バイトを超える名前
/// - 後: HIWORD が 0 ならアトムの `Err`、他は 0 の前までの名前 @test(a_name_is_an_atom_or_a_string)
pub fn name(guest: &mut Guest<'_>, at: Va) -> Result<Result<Vec<u8>, u16>, Halt> {
    if at.get() >> 16 == 0 {
        return Ok(Err(u16::clamped(at.get())));
    }
    guest.c_string(at, NAME_LIMIT)?.map(Ok).ok_or(refused(User32Case::NameOver256Bytes))
}

/// クラスの名前の引数。W 版の名前は ASCII だけを扱う。
///
/// # Errors
///
/// [`name`] の拒むもの、W 版は ASCII でない名前か 256 語を超える名前。
///
/// # 契約
/// - 拒む: W 版の ASCII でない名前と 256 語を超える名前
/// - 後: A 版は [`name`] と同じ、W 版は ASCII の名前のバイトかアトム @test(a_wide_class_name_is_ascii)
pub fn class_name<L: Letters>(guest: &mut Guest<'_>, at: Va) -> Result<Result<Vec<u8>, u16>, Halt> {
    if L::ENCODING == Encoding::Ansi || at.get() >> 16 == 0 {
        return name(guest, at);
    }
    let units = guest.wide_string(at, NAME_LIMIT)?.ok_or(refused(User32Case::ClassNameOver256Words))?;
    let ascii = units.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect::<Option<Vec<u8>>>();
    ascii.map(Ok).ok_or(refused(User32Case::NonAsciiClassName))
}

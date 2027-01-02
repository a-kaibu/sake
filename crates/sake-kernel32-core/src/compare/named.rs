//! `CompareStringEx`: 地域を名前で渡す `CompareStringW` (guest/locex.golden)。

use sake_winapi::args::{DataLength, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::LongPtr;
use sake_winapi::step::{Answer, Halt};

use super::locale::Collator;
use super::{Collation, compare_wide, refused};
use crate::cases::Kernel32Case;
use crate::locale::by_name::{ByName, by_name};

/// 地域の名前の単位の数の上限。
const MAX_NAME: usize = 260;

/// `CompareStringEx` の引数: 名前・旗・二つの列と長さ・版・予約・並べ方のハンドル。
type Args = (Va, Flags, Va, DataLength, Va, DataLength, Va, Va, LongPtr);

/// 名前の指す地域の並べ方。NULL は既定の地域。
fn named(state: &mut dyn Collation, name: Va) -> Result<Collator, Halt> {
    if name.get() == 0 {
        return Ok(Collator::Default);
    }
    let units = state.guest().wide_string(name, MAX_NAME)?.ok_or(refused(Kernel32Case::NameOver260Chars))?;
    match by_name(&units) {
        ByName::Default => Ok(Collator::Default),
        ByName::Invariant | ByName::Unknown => Ok(Collator::Invariant),
        ByName::Bad => Ok(Collator::Invalid),
        ByName::Listed(Some(id)) => Collator::of(id).ok_or(refused(Kernel32Case::OtherLocale)),
        ByName::Listed(None) => Err(refused(Kernel32Case::OtherLocale)),
    }
}

/// `CompareStringEx`。予約の引数は見ない。
///
/// # Errors
/// 測っていない地域・字・版の指定は扱わない使い方。
///
/// # 契約
/// - 後: 0 でないハンドルと名前の形でない地域は 0 と `ERROR_INVALID_PARAMETER`、他は同じ地域の `CompareStringW` の順 @test(sake::guests locex::the_default_host_matches_windows)
pub fn compare_string_ex(state: &mut dyn Collation, (name, flags, first, first_len, second, second_len, version, _, handle): Args) -> Result<Answer, Halt> {
    if handle.0 != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if version.get() != 0 {
        return Err(refused(Kernel32Case::ReservedLocaleArgument));
    }
    let collator = named(state, name)?;
    compare_wide(state, collator, (flags, first, first_len, second, second_len))
}

//! IDWriteFactory::CreateNumberSubstitution。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{Bool32, ComObject, EnumNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, Operation, Step};

use super::makers::{Made, Makers, Wanted, begun, done, operation, resumed, thrown};
use crate::analysis::numbers::rules::{Digits, digits_of};
use crate::cases::DwriteCase;
use crate::locales::names::{Found, native};
use crate::locales::tagged;
use crate::strings::STRING_LIMIT;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 数字の置き換えの方法 (DWRITE_NUMBER_SUBSTITUTION_METHOD) の、地域の名前の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// 地域の数字の設定に従う (FROM_CULTURE・NATIONAL): 名前を NLS に尋ねる。
    Culture,
    /// 置き換えない (NONE): 名前を見ない。
    Keep,
    /// 前後の文字か伝統の数字に従う (CONTEXTUAL・TRADITIONAL): 名前の形を見て、伝統の数字を知らない言語だけ NLS に尋ねる。
    Script,
}

/// 番号の方法。
///
/// # 契約
/// - 拒む: 4 を超える番号なら `None`
/// - 後: 0 と 3 は `Culture`、2 は `Keep`、1 と 4 は `Script` @kani(dwrite_substitution_methods) @test(sake::guests dwlocale::the_default_host_matches_windows)
#[must_use]
pub const fn method_of(number: u32) -> Option<Method> {
    match number {
        0 | 3 => Some(Method::Culture),
        1 | 4 => Some(Method::Script),
        2 => Some(Method::Keep),
        _ => None,
    }
}

operation! {
    /// IDWriteFactory::CreateNumberSubstitution。
    ///
    /// 後: まず出力先を NULL にする。知らない方法、NLS に無い名前、文脈か伝統の置き換えの受けない形の名前は投げて E_INVALIDARG、
    /// 置き換えない方法の他の NULL の名前は投げずに E_INVALIDARG。他は新しい数字の置き換え。NLS が名前を短くして受けるか受けなければ、
    /// 最後のエラーは ERROR_INVALID_PARAMETER (受けずに初めて投げるなら 0)。
    CreateNumberSubstitution((ComObject, EnumNumber, Va, Bool32, WordOut)) = substitution
}

/// # 契約
/// - 後: 方法と名前で、数字の置き換えか投げる頼みか E_INVALIDARG @test(tests::the_name_decides_the_substitution) @test(sake::guests dwlocale::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwfirst::the_default_host_matches_windows)
fn substitution(mut makers: Makers<'_>, (this, method, locale, _ignore, out): (ComObject, EnumNumber, Va, Bool32, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    let made = |digits, error| Step::Ask(Wanted::Substitution(digits), Made::Written(out, error));
    let method_number = method.0;
    let Some(method) = method_of(method_number) else { return Ok(thrown(None, E_INVALIDARG)) };
    if method == Method::Keep {
        return Ok(made(Digits::Keep, None));
    }
    if locale.get() == 0 {
        return Ok(done(E_INVALIDARG));
    }
    let name = makers.guest.wide_string(locale, STRING_LIMIT)?.ok_or_else(|| Halt::Refused(DwriteCase::LongString.into()))?;
    if method == Method::Script {
        if !tagged(&name) {
            return Ok(thrown(None, E_INVALIDARG));
        }
        if native(&name) {
            return Ok(made(digits_of(method_number, &name), None));
        }
    }
    Ok(match makers.table.find_name(&name) {
        Found::Exact => made(digits_of(method_number, &name), None),
        Found::Shortened => made(digits_of(method_number, &name), Some(WinError::INVALID_PARAMETER)),
        Found::Unknown => thrown(Some(WinError::INVALID_PARAMETER), E_INVALIDARG),
    })
}

//! 値を比べる関数 (oleaut32 の `VarCmp`・`VarBstrCmp`)。
//!
//! 全て Windows 実機 (guest/varcmp.golden・guest/varcmpkind.golden・guest/varcmpedge.golden) で測った。
//! - 答えは VARCMP_LT (0)・VARCMP_EQ (1)・VARCMP_GT (2) か、どちらかが VT_NULL なら VARCMP_NULL (3)。
//! - 種類の組だけで断るもの ([`together`]) は、VT_NULL より先に断る。
//! - 数どうしは [`order::ordered`]、文字列どうしは VarBstrCmp と同じ。文字列はどの数よりも大きい。VT_EMPTY は、一文字も無い文字列と等しく、他の文字列より小さい。
//! - 数と文字列の組は、種類の一番上のビット (VT_HARDTYPE) で変わる (guest/varcmphard.golden)。
//!   数の側だけに在れば、文字列を数の種類の値に読んで比べ、読めなければ数が小さい。文字列の側だけに在れば、数を文字列に綴って VarBstrCmp で比べる。
//!   両方に在れば、日時は文字列を数に読んで比べ、他の数は、文字列が負の数なら数が大きく、他は数が小さい。
//! - 地域 0 の VarBstrCmp は、旗を見ずに 16 ビットの単位の値の順に比べる。他の地域は、どちらかが 0 バイトなら単位の数の順で、他は地域、旗の順に確かめる
//!   (一バイトの BSTR は単位の無い文字列)。
//! - 地域の順で比べるプロセスで最初の呼び出しは、最後のエラーを 0 にする。

use core::cmp::Ordering;

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::codepage::valid::measured_locale_validity;
use sake_kernel32_core::compare::{Unordered, linguistic_order};
use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind, Whole};
use sake_variant::decimal::Decimal;
use sake_variant::locale::Locale;
use sake_variant::math::compute::Operand;
use sake_variant::math::grade::Grade;
use sake_variant::math::order;
use sake_winapi::alloc::Collated;
use sake_winapi::args::{Flags, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::VariantAt;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::bstr::shared;
use crate::cases::Oleaut32Case;
use crate::change::{DISPATCH, EMPTY, NULL, TEXT, amount};
use crate::kind::{Sides, Together, hard, seen, together};
use crate::safearray::make::guest;
use crate::safearray::{E_INVALIDARG, Fail, settled};
use crate::variant::{Speaking, Stored, refused};

mod mixed;
use mixed::{Counted, mixed};

/// 比べる関数が借りる、メモリとヒープと日付と並べ方の覚えと、プロセスのコードページのロケール。
pub struct Comparing<'a> {
    /// メモリとヒープと日付と並べ方の覚え。
    pub machine: &'a mut dyn Collated,
    /// 既定のロケール。
    pub default: Locale,
}

impl Comparing<'_> {
    /// 値を扱う手順が借りる形。
    fn speaking(&mut self) -> Speaking<'_> {
        Speaking { machine: &mut *self.machine, default: self.default }
    }

    /// 呼んだプロセスのメモリ。
    fn memory(&mut self) -> Guest<'_> {
        guest(&mut *self.machine)
    }

    /// BSTR の中身。NULL は空。
    fn contents(&mut self, at: u32) -> Result<Vec<u8>, Fail> {
        shared::contents(&mut *self.machine, Va::new(at))
    }

    /// 既定のロケールのコードページ。
    const fn code_page(&self) -> CodePage {
        match self.default {
            Locale::Japanese => CodePage::Japanese,
            Locale::English => CodePage::Western,
        }
    }
}

/// VARCMP_NULL。
const NOTHING: u32 = 3;
/// VT_I4。
const LONG: u16 = 3;
/// VT_INT。
const INT: u16 = 0x16;
/// 真偽の値を True と False で書く旗 (VARIANT_ALPHABOOL)。
const ALPHABOOL: u16 = 2;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// 種類 `kind` の数か VT_EMPTY の `value`。
///
/// # 契約
/// - 拒む: 桁の数が 28 を超える DECIMAL は `Unsupported`、数でない種類は E_INVALIDARG
/// - 後: 種類の通りの値。VT_INT は VT_I4、VT_EMPTY は 0 @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpkind::the_default_host_matches_windows)
fn operand(kind: u16, value: Stored) -> Result<Operand, Fail> {
    if kind == EMPTY {
        return Ok(Operand { grade: Grade::Empty, amount: Amount::Whole(Whole::Long, 0) });
    }
    let found = Kind::of(if kind == INT { LONG } else { kind }).ok_or(Fail::Code(E_INVALIDARG))?;
    let grade = Grade::of(found).ok_or(Fail::Code(E_INVALIDARG))?;
    let [low, high] = value.data;
    let amount = if found == Kind::Decimal {
        Amount::Decimal(Decimal::compared(value.words).ok_or(case(Oleaut32Case::CompareDecimalScale))?)
    } else {
        amount(found, Halves { low, high }.joined())
    };
    Ok(Operand { grade, amount })
}

/// バイトの列の、16 ビットの単位。終わりの半端な一バイトは落とす。
///
/// # 契約
/// - 後: 二バイトずつの単位 @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}

/// 地域 0 の、バイトの列 `left` と `right` の順。
///
/// # 契約
/// - 後: 短い方の長さまでの単位の値、半端な一バイト、長さの順に比べた順 @test(sake::guests varcmpedge::the_default_host_matches_windows) @test(binary_order_is_total)
fn binary(left: &[u8], right: &[u8]) -> Ordering {
    let common = left.len().min(right.len());
    let split = |bytes: &[u8]| {
        let bytes: Vec<u8> = bytes.iter().take(common).copied().collect();
        (units(&bytes), bytes.as_chunks::<2>().1.to_vec())
    };
    split(left).cmp(&split(right)).then(left.len().cmp(&right.len()))
}

/// 地域 `locale` の並べ方のコードページ。
///
/// # 契約
/// - 拒む: 無い地域は、最後のエラーを ERROR_INVALID_PARAMETER にして E_INVALIDARG。並べ方を測っていない地域は `Unsupported`
/// - 後: 利用者とシステムの既定の地域ならプロセスのコードページ @test(sake::guests varcmpkind::the_default_host_matches_windows)
fn sorting(state: &mut Comparing<'_>, locale: u32) -> Result<CodePage, Fail> {
    match locale {
        0x400 | 0x800 => Ok(state.code_page()),
        0x409 | 0x7F => Ok(CodePage::Western),
        0x411 => Ok(CodePage::Japanese),
        _ if measured_locale_validity(LocaleNumber(locale), Flags(1)) == Some(false) => {
            state.machine.keep_error(WinError::INVALID_PARAMETER)?;
            Err(Fail::Code(E_INVALIDARG))
        }
        _ => Err(case(Oleaut32Case::CompareLocale)),
    }
}

/// BSTR `left` と `right` の、地域 `locale` と旗 `flags` での順。
///
/// # 契約
/// - 拒む: [`ordering`] の拒むもの、読めない中身は `End`
/// - 後: NULL は一文字も無い文字列 @test(sake::guests varcmpkind::the_default_host_matches_windows)
fn texts(state: &mut Comparing<'_>, (left, right): (u32, u32), settings: (u32, u32)) -> Result<Ordering, Fail> {
    let (left, right) = (state.contents(left)?, state.contents(right)?);
    ordering(state, (&left, &right), settings)
}

/// 中身のバイトの列 `left` と `right` の、地域 `locale` と旗 `flags` での順。
///
/// # 契約
/// - 拒む: 受け取らない旗は最後のエラーを ERROR_INVALID_FLAGS にして E_INVALIDARG、[`sorting`] の拒むもの、並べ方を測っていない文字は `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows) @test(sake::guests varcmprun::the_default_host_matches_windows)
fn ordering(state: &mut Comparing<'_>, (left, right): (&[u8], &[u8]), (locale, flags): (u32, u32)) -> Result<Ordering, Fail> {
    if locale == 0 {
        return Ok(binary(left, right));
    }
    let (bare, left, right) = (left.is_empty() || right.is_empty(), units(left), units(right));
    if bare {
        return Ok(left.len().cmp(&right.len()));
    }
    let code_page = sorting(state, locale)?;
    match linguistic_order(&left, &right, flags, code_page) {
        Ok(order) => {
            if state.machine.first_compare() {
                state.machine.keep_error(WinError::SUCCESS)?;
            }
            Ok(order)
        }
        Err(Unordered::Flags) => {
            state.machine.keep_error(WinError::INVALID_FLAGS)?;
            Err(Fail::Code(E_INVALIDARG))
        }
        Err(Unordered::Unmeasured) => Err(case(Oleaut32Case::CompareText)),
    }
}

/// 数と文字列の組の、地域 `locale` で数を読み書きするロケール。無い地域なら `None`。
///
/// # 契約
/// - 拒む: 測っていない地域は `Unsupported`
/// - 後: 0・0x400・0x800 はプロセスのコードページのロケール @test(sake::guests varcmphard::the_default_host_matches_windows)
fn numbering(default: Locale, locale: u32) -> Result<Option<Locale>, Fail> {
    if let Some(found) = Locale::of(locale, default) {
        return Ok(Some(found));
    }
    if measured_locale_validity(LocaleNumber(locale), Flags(1)) == Some(false) {
        return Ok(None);
    }
    Err(case(Oleaut32Case::CompareLocale))
}

/// 番地 `left` と `right` の VARIANT を比べた答え。
///
/// # 契約
/// - 拒む: 比べられない種類の組は [`together`] の HRESULT、NULL でないオブジェクトと [`operand`]・[`texts`] の拒むもの。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
fn compared(state: &mut Comparing<'_>, (left, right): (Va, Va), settings: (u32, u32)) -> Result<u32, Fail> {
    let (first, second) = (Stored::read(&mut state.memory(), left)?, Stored::read(&mut state.memory(), right)?);
    let kinds = (seen(first.kind), seen(second.kind));
    let ([low, _], [other, _]) = (first.data, second.data);
    if (kinds.0 == DISPATCH && low != 0) || (kinds.1 == DISPATCH && other != 0) {
        return Err(case(Oleaut32Case::DefaultProperty));
    }
    match together(Sides { left: kinds.0, right: kinds.1 }) {
        Together::Refused(refused) => return Err(Fail::Code(refused.hresult())),
        Together::Codes => return Ok(order::code(low.cast_signed().cmp(&other.cast_signed()))),
        Together::Values => {}
    }
    let hard = (hard(first.kind), hard(second.kind));
    let order = match kinds {
        (NULL, _) | (_, NULL) => return Ok(NOTHING),
        (TEXT, TEXT) => texts(state, (low, other), settings)?,
        (EMPTY, TEXT) => 0.cmp(&units(&state.contents(other)?).len()),
        (TEXT, EMPTY) => units(&state.contents(low)?).len().cmp(&0),
        (TEXT, kind) => return turned(mixed(state, Counted { kind, stored: second, hard: hard.1 }, (low, hard.0), settings).map(order::code)),
        (kind, TEXT) => mixed(state, Counted { kind, stored: first, hard: hard.0 }, (other, hard.1), settings)?,
        _ => order::ordered(&operand(kinds.0, first)?, &operand(kinds.1, second)?).map_err(refused)?,
    };
    Ok(order::code(order))
}

/// 数を左にした答え `done` を、左右を入れ替えた答えにする。
///
/// # 契約
/// - 後: 失敗の HRESULT も順の番号も 2 から引いた値 (Windows の通り) @test(sake::guests varcmphard::the_default_host_matches_windows)
const fn turned(done: Result<u32, Fail>) -> Result<u32, Fail> {
    match done {
        Ok(code) | Err(Fail::Code(code)) => Ok(order::reversed(code)),
        Err(halt) => Err(halt),
    }
}

/// `VarCmp(左, 右, 地域, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: [`compared`] @test(sake::guests varcmp::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_cmp(mut state: Comparing<'_>, (left, right, locale, flags): (VariantAt, VariantAt, LocaleNumber, Flags)) -> Result<Answer, Halt> {
    let done = compared(&mut state, (left.at(), right.at()), (locale.0, flags.0));
    settled(done)
}

/// `VarBstrCmp(左, 右, 地域, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: [`texts`] @test(sake::guests varcmpkind::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_bstr_cmp(mut state: Comparing<'_>, (left, right, locale, flags): (Va, Va, LocaleNumber, Flags)) -> Result<Answer, Halt> {
    let done = texts(&mut state, (left.get(), right.get()), (locale.0, flags.0)).map(order::code);
    settled(done)
}

/// 扱わない使い方の失敗。
fn case(case: Oleaut32Case) -> Fail {
    Fail::Halt(Halt::Refused(case.into()))
}

#[cfg(test)]
mod tests;

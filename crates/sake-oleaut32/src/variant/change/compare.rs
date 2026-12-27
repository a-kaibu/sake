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

use sake_num::{Absent, OrAbsent};
use core::cmp::Ordering;

use sake::end::End;
use sake::run::CodePage;
use sake::guest::Va;
use sake_variant::{DATE, number};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, LocaleNumber};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32::compare::{Unordered, linguistic_order};
use sake_variant::math::compute::Operand;
use sake_variant::math::grade::Grade;
use sake_variant::math::order;

use crate::Oleaut32;
use crate::answer::{E_INVALIDARG, Stop, failed, settled};
use crate::bstr;
use crate::cases::Oleaut32Case;
use crate::needs;

use super::super::kind::{Together, together};
use sake_variant::amount::{Amount, Kind, Whole};
use sake_variant::decimal::{Decimal, Precise};
use super::{Asked, Content, DISPATCH, EMPTY, NULL, Stops, Stored, TEXT, TRUTH, amount, plain, spelled};
use sake_variant::locale::Locale;

/// 値を比べる関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "VarBstrCmp", var_bstr_cmp),
    api!(Oleaut32, "VarCmp", var_cmp),
];

/// VARCMP_NULL。
const NOTHING: u32 = 3;
/// VT_I4。
const LONG: u16 = 3;
/// VT_INT。
const INT: u16 = 0x16;
/// VT_HARDTYPE。
const HARD: u16 = 0x8000;
/// 真偽の値を True と False で書く旗 (VARIANT_ALPHABOOL)。
const ALPHABOOL: u16 = 2;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// 種類の語の、VarCmp の見ない一番上のビットを除いたビット。
const SEEN: u16 = 0x7FFF;

/// 順 `order` の答え。
///
/// # 契約
/// - 後: 小さいなら 0、等しいなら 1、大きいなら 2 @test(sake::guests varcmp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
const fn answer(order: Ordering) -> u32 {
    match order {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    }
}

/// 種類 `kind` の数か VT_EMPTY の `value`。
///
/// # 契約
/// - 拒む: 桁の数が 28 を超える DECIMAL は `Unsupported`、数でない種類は E_INVALIDARG
/// - 後: 種類の通りの値。VT_INT は VT_I4、VT_EMPTY は 0 @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpkind::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
fn operand(kind: u16, value: Stored) -> Result<Operand, Stop> {
    if kind == EMPTY {
        return Ok(Operand { grade: Grade::Empty, amount: Amount::Whole(Whole::Long, 0) });
    }
    let found = Kind::of(if kind == INT { LONG } else { kind }).ok_or(failed(E_INVALIDARG))?;
    let grade = Grade::of(found).ok_or(failed(E_INVALIDARG))?;
    let [low, high] = value.data;
    let amount = if found == Kind::Decimal {
        Amount::Decimal(Decimal::compared(value.words).ok_or(unsupported("VarCmp", Oleaut32Case::CompareDecimalScale))?)
    } else {
        amount(found, u64::from(high) << 32 | u64::from(low))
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
/// - 後: 短い方の長さまでの単位の値、半端な一バイト、長さの順に比べた順 @test(sake::guests varcmpedge::the_default_host_matches_windows) @test(prop::binary_order_is_total)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 地域はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<CodePage, Stop>)]
fn sorting(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, locale: u32) -> Result<CodePage, Stop> {
    match locale {
        0x400 | 0x800 => Ok(ctx.core().code_page),
        0x409 | 0x7F => Ok(CodePage::Western),
        0x411 => Ok(CodePage::Japanese),
        _ if sake_kernel32::codepage::valid::measured_locale_validity(LocaleNumber(locale), Flags(1)) == Some(false) => {
            ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            Err(failed(E_INVALIDARG))
        }
        _ => Err(unsupported(api, Oleaut32Case::CompareLocale).into()),
    }
}

/// BSTR `left` と `right` の、地域 `locale` と旗 `flags` での順。
///
/// # 契約
/// - 拒む: [`ordering`] の拒むもの、読めない中身は `End`
/// - 後: NULL は一文字も無い文字列 @test(sake::guests varcmpkind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, (u32, u32), (u32, u32)) -> Result<Ordering, Stop>)]
fn texts(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, (left, right): (u32, u32), settings: (u32, u32)) -> Result<Ordering, Stop> {
    let (left, right) = (bstr::contents(ctx, api, left)?, bstr::contents(ctx, api, right)?);
    ordering(ctx, api, (&left, &right), settings)
}

/// 中身のバイトの列 `left` と `right` の、地域 `locale` と旗 `flags` での順。
///
/// # 契約
/// - 拒む: 受け取らない旗は最後のエラーを ERROR_INVALID_FLAGS にして E_INVALIDARG、[`sorting`] の拒むもの、並べ方を測っていない文字は `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows) @test(sake::guests varcmprun::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 中身はどのバイトの列でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, (&[u8], &[u8]), (u32, u32)) -> Result<Ordering, Stop>)]
fn ordering(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, (left, right): (&[u8], &[u8]), (locale, flags): (u32, u32)) -> Result<Ordering, Stop> {
    if locale == 0 {
        return Ok(binary(left, right));
    }
    let (bare, left, right) = (left.is_empty() || right.is_empty(), units(left), units(right));
    if bare {
        return Ok(left.len().cmp(&right.len()));
    }
    let code_page = sorting(ctx, api, locale)?;
    match linguistic_order(&left, &right, flags, code_page) {
        Ok(order) => {
            needs::first_compare(ctx)?;
            Ok(order)
        }
        Err(Unordered::Flags) => {
            ctx.set_last_error(WinError::INVALID_FLAGS)?;
            Err(failed(E_INVALIDARG))
        }
        Err(Unordered::Unmeasured) => Err(unsupported(api, Oleaut32Case::CompareText).into()),
    }
}

/// 数と文字列の組の、地域 `locale` で数を読み書きするロケール。無い地域なら `None`。
///
/// # 契約
/// - 拒む: 測っていない地域は `Unsupported`
/// - 後: 0・0x400・0x800 はプロセスのコードページのロケール @test(sake::guests varcmphard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 地域はゲストの値で、u32 の全ての値をとる
fn numbering(ctx: &Ctx<'_, '_, Oleaut32>, locale: u32) -> Result<Option<Locale>, Stop> {
    if let Some(found) = Locale::of(locale, standard(ctx)) {
        return Ok(Some(found));
    }
    if sake_kernel32::codepage::valid::measured_locale_validity(LocaleNumber(locale), Flags(1)) == Some(false) {
        return Ok(None);
    }
    Err(unsupported("VarCmp", Oleaut32Case::CompareLocale).into())
}

/// プロセスのコードページのロケール。
///
/// # 契約
/// - 後: 日本語のコードページなら日本語、西欧なら英語 @test(sake::guests varcmphard::the_default_host_matches_windows)
const fn standard(ctx: &Ctx<'_, '_, Oleaut32>) -> Locale {
    match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    }
}

/// VARIANT の片側: 数。
#[derive(Debug, Clone, Copy)]
struct Counted {
    /// 一番上のビットを除いた種類。
    kind: u16,
    /// VARIANT の値。
    stored: Stored,
    /// 種類に VT_HARDTYPE が在る。
    hard: bool,
}

/// 文字列 `string` を数 `number` の種類の値に読んだ (`dated` なら日時に読んだ)、数と文字列の順。読めなければ `None`。
///
/// # 契約
/// - 拒む: [`operand`] の拒むもの、kome の失敗なら `End`
/// - 後: 真偽の値の数は文字列を真偽の値に、`dated` なら日時 (その書き方でなければ数) に、他は数に読む。空の文字列は読めない。`&` で始まる数だけの他は、読むときに最後のエラーを 0 にする @test(sake::guests varcmphard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, (u32, bool), u32) -> Result<Option<Ordering>, Stop>)]
fn read_as(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, (string, dated): (u32, bool), locale: u32) -> Result<Option<Ordering>, Stop> {
    const API: &str = "VarCmp";
    if string == 0 {
        return Ok(None);
    }
    let text = units(&bstr::contents(ctx, API, string)?);
    let mut left = operand(number.kind, number.stored)?;
    let found = numbering(ctx, locale)?;
    let right = if dated {
        let Some(_) = found else { return Ok(None) };
        match plain(ctx, API, Content::Text(Some(string).filter(|at| *at != 0)), TEXT, Asked { kind: DATE, flags: 0, locale }) {
            Ok([_, _, low, high]) => Operand { grade: Grade::Date, amount: amount(Kind::Date, u64::from(high) << 32 | u64::from(low)) },
            // 日時の書き方でない文字列は、数に読む。
            Err(Stop::Answer(_)) => match found.and_then(|lc| number::read(&text, lc).ok()).and_then(|read| Amount::Text(read).double().ok()) {
                Some(real) => Operand { grade: Grade::Date, amount: Amount::Real(real, Precise::Fifteen) },
                None => return Ok(None),
            },
            Err(end) => return Err(end),
        }
    } else {
        let fallback = standard(ctx);
        let lc = found.absent(Absent::Declined, fallback);
        let truth = number.kind == TRUTH;
        if !number::bare(&text, truth) {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        let spelled_truth = if truth { number::truth(&text, lc) } else { None };
        let read = match spelled_truth {
            Some(_) => None,
            None => match number::read(&text, lc).map(Amount::Text) {
                Ok(read) => match read.double() {
                    Ok(real) => Some((read, real)),
                    Err(_) => return Ok(None),
                },
                Err(_) => return Ok(None),
            },
        };
        match read {
            _ if truth => {
                let set = spelled_truth.absent(Absent::Declined, read.is_some_and(|(_, real)| real != 0.0));
                Operand { grade: Grade::Short, amount: Amount::Truth(if set { -1 } else { 0 }) }
            }
            Some((read, real)) => {
                // 単精度の数も、文字列とは倍精度で比べる。範囲の外の DECIMAL と通貨は符号の側に在るとする。
                if left.grade == Grade::Single {
                    left.grade = Grade::Double;
                }
                let fits = match left.grade {
                    Grade::Decimal => read.decimal().is_ok(),
                    Grade::Money => read.money().is_ok(),
                    Grade::Empty | Grade::Byte | Grade::Short | Grade::Long | Grade::Huge | Grade::Single | Grade::Double | Grade::Date => true,
                };
                Operand { grade: Grade::Double, amount: if fits { read } else { Amount::Real(real, Precise::Fifteen) } }
            }
            None => return Ok(None),
        }
    };
    Ok(Some(order::ordered(&left, &right).map_err(|refused| refused.stop(API))?))
}

/// 数 `number` を文字列に綴った、数と文字列の順。
///
/// # 契約
/// - 拒む: [`ordering`] の拒むもの。無い地域の日時は最後のエラーを ERROR_INVALID_PARAMETER にして E_FAIL
/// - 後: 数の綴り (真偽の値は True か False) と文字列の VarBstrCmp の順。綴った文字列を放すので、最後のエラーは 0 @test(sake::guests varcmphard::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, u32, (u32, u32)) -> Result<Ordering, Stop>)]
fn written_as(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, string: u32, (locale, flags): (u32, u32)) -> Result<Ordering, Stop> {
    const API: &str = "VarCmp";
    let text = bstr::contents(ctx, API, string)?;
    let lc = match numbering(ctx, locale)? {
        Some(found) => found,
        None if number.kind == DATE => {
            ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            return Err(failed(E_FAIL));
        }
        None => standard(ctx),
    };
    let shown = operand(number.kind, number.stored)?.amount;
    let written = spelled(&shown, number.kind, Asked { kind: TEXT, flags: ALPHABOOL, locale: 0 }, lc).map_err(|refused| refused.stop(API))?;
    let written: Vec<u8> = written.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let order = ordering(ctx, API, (&written, &text), (locale, flags));
    ctx.set_last_error(WinError::SUCCESS)?;
    order
}

/// 数 `number` と文字列 `string` の順。
///
/// # 契約
/// - 拒む: [`read_as`] と [`written_as`] の拒むもの
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmphard::the_default_host_matches_windows) @test(sake::guests varcmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, (u32, bool), (u32, u32)) -> Result<Ordering, Stop>)]
fn mixed(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, (string, hard): (u32, bool), settings: (u32, u32)) -> Result<Ordering, Stop> {
    let (locale, _) = settings;
    match (number.hard, hard) {
        (false, false) => Ok(Ordering::Less),
        (false, true) => written_as(ctx, number, string, settings),
        (true, false) => Ok(read_as(ctx, number, (string, number.kind == DATE), locale)?.absent(Absent::Windows("varcmphard"), Ordering::Less)),
        (true, true) if number.kind == DATE => Ok(read_as(ctx, number, (string, false), locale)?.absent(Absent::Windows("varcmphard"), Ordering::Less)),
        (true, _) => {
            let zero = Counted { kind: LONG, stored: Stored { kind: LONG, data: [0, 0], words: [0; 4] }, hard: true };
            let below = read_as(ctx, zero, (string, false), locale)? == Some(Ordering::Greater);
            Ok(if below { Ordering::Greater } else { Ordering::Less })
        }
    }
}

/// 番地 `left` と `right` の VARIANT を比べた答え。
///
/// # 契約
/// - 拒む: 比べられない種類の組は [`together`] の HRESULT、NULL でないオブジェクトと [`operand`]・[`texts`] の拒むもの。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmp::the_default_host_matches_windows) @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va), (u32, u32)) -> Result<u32, Stop>)]
fn compared(ctx: &mut Ctx<'_, '_, Oleaut32>, (left, right): (Va, Va), settings: (u32, u32)) -> Result<u32, Stop> {
    const API: &str = "VarCmp";
    let (first, second) = (Stored::read(ctx, left.get())?, Stored::read(ctx, right.get())?);
    let kinds = (first.kind & SEEN, second.kind & SEEN);
    let ([low, _], [other, _]) = (first.data, second.data);
    if (kinds.0 == DISPATCH && low != 0) || (kinds.1 == DISPATCH && other != 0) {
        return Err(unsupported(API, Oleaut32Case::DefaultProperty).into());
    }
    match together(kinds.0, kinds.1) {
        Together::Refused(refused) => return Err(failed(refused.hresult())),
        Together::Codes => return Ok(answer(low.cast_signed().cmp(&other.cast_signed()))),
        Together::Values => {}
    }
    let hard = (first.kind & HARD != 0, second.kind & HARD != 0);
    let order = match kinds {
        (NULL, _) | (_, NULL) => return Ok(NOTHING),
        (TEXT, TEXT) => texts(ctx, API, (low, other), settings)?,
        (EMPTY, TEXT) => 0.cmp(&units(&bstr::contents(ctx, API, other)?).len()),
        (TEXT, EMPTY) => units(&bstr::contents(ctx, API, low)?).len().cmp(&0),
        (TEXT, kind) => return turned(mixed(ctx, Counted { kind, stored: second, hard: hard.1 }, (low, hard.0), settings).map(answer)),
        (kind, TEXT) => mixed(ctx, Counted { kind, stored: first, hard: hard.0 }, (other, hard.1), settings)?,
        _ => order::ordered(&operand(kinds.0, first)?, &operand(kinds.1, second)?).map_err(|refused| refused.stop(API))?,
    };
    Ok(answer(order))
}

/// 数を左にした答え `done` を、左右を入れ替えた答えにする。
///
/// # 契約
/// - 後: 失敗の HRESULT も順の番号も 2 から引いた値 (Windows の通り) @test(sake::guests varcmphard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
fn turned(done: Result<u32, Stop>) -> Result<u32, Stop> {
    let swap = |code: u32| 2_u32.wrapping_sub(code);
    match done {
        Ok(code) | Err(Stop::Answer(Reply::Return(code))) => Ok(swap(code)),
        Err(stop) => Err(stop),
    }
}

/// `VarCmp(左, 右, 地域, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`compared`] @test(sake::guests varcmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, LocaleNumber, Flags)) -> Result<Reply, End>)]
fn var_cmp(ctx: &mut Ctx<'_, '_, Oleaut32>, (left, right, locale, flags): (Va, Va, LocaleNumber, Flags)) -> Result<Reply, End> {
    let done = compared(ctx, (left, right), (locale.0, flags.0));
    settled(done)
}

/// `VarBstrCmp(左, 右, 地域, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`texts`] @test(sake::guests varcmpkind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, LocaleNumber, Flags)) -> Result<Reply, End>)]
fn var_bstr_cmp(ctx: &mut Ctx<'_, '_, Oleaut32>, (left, right, locale, flags): (Va, Va, LocaleNumber, Flags)) -> Result<Reply, End> {
    let done = texts(ctx, "VarBstrCmp", (left.get(), right.get()), (locale.0, flags.0)).map(answer);
    settled(done)
}

#[cfg(test)]
mod prop {
    use super::binary;
    use proptest::prelude::*;

    proptest! {
        /// 地域 0 の順は、左右を入れ替えれば逆で、等しいのは同じ列だけ。始めの一単位が違えばその値の順。
        #[test]
        fn binary_order_is_total(left: Vec<u8>, right: Vec<u8>) {
            prop_assert_eq!(binary(&left, &right), binary(&right, &left).reverse());
            prop_assert_eq!(binary(&left, &right).is_eq(), left == right);
            if let ([a, b, ..], [c, d, ..]) = (left.as_slice(), right.as_slice()) && (a, b) != (c, d) {
                prop_assert_eq!(binary(&left, &right), (b, a).cmp(&(d, c)));
            }
        }
    }
}

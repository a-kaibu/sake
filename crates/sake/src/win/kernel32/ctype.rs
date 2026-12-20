//! 文字の種類と大文字・小文字の写し (kernel32 の `GetStringTypeW`・`LCMapStringW`)。
//!
//! 表は Windows 実機で測った UTF-16 の全ての単位 (0000..FFFF) の CT_CTYPE1・CT_CTYPE2・CT_CTYPE3 の値と、
//! LCMAP_LOWERCASE・LCMAP_UPPERCASE の写し (guest/ctype.golden から build/ctype.rs が作る)。一単位ずつ引き、
//! サロゲートも一単位として引く (実機で 256 単位ずつ問うた値と一単位ずつ問うた値が同じ)。写しは測った
//! ロケール (0・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・英語 0x409・日本語 0x411) で同じ。
//! MSVC6 の C 実行時ライブラリは起動で、ANSI コードページの 256 バイトを UTF-16 にして種類と写しを引く。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_units};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

include!(concat!(env!("OUT_DIR"), "/ctype_table.rs"));

/// 文字の種類と写しの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetStringTypeW", get_string_type_w),
    api!(Kernel32, "LCMapStringW", lc_map_string_w),
];

/// CT_CTYPE3 の C3_NONSPACING (非スペーシング文字)。
pub(in crate::win) const C3_NONSPACING: u16 = 0x1;
/// CT_CTYPE3 の C3_ALPHA。
pub(in crate::win) const C3_ALPHA: u16 = 0x8000;
/// 実機で ERROR_INVALID_FLAGS と測った GetStringTypeW の種類。
const BAD_TYPES: [u32; 7] = [0, 3, 5, 6, 7, 8, 0x10];
/// LCMAP_LOWERCASE・LCMAP_UPPERCASE。
const LCMAP_LOWERCASE: u32 = 0x100;
const LCMAP_UPPERCASE: u32 = 0x200;
/// 実機で ERROR_INVALID_FLAGS と測った LCMapStringW のフラグ。
const BAD_FLAGS: [u32; 2] = [0, 0x8000_0000];
/// 写しが 0x411 と同じと測ったロケール。
const LOCALES: [u32; 5] = [0, 0x400, 0x409, 0x411, 0x800];
/// 実機で ERROR_INVALID_PARAMETER と測ったロケール。
const BAD_LOCALES: [u32; 1] = [0x12345];

/// 文字の種類の表。
#[derive(Clone, Copy)]
enum Kind {
    /// CT_CTYPE1。
    Ctype1,
    /// CT_CTYPE2。
    Ctype2,
    /// CT_CTYPE3。
    Ctype3,
}

impl Kind {
    /// 種類の表 (始め, 終わり, 値)。
    ///
    /// # 契約
    /// - 後: 0000 から FFFF まで隙間の無い値の続き
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> &[(u16, u16, u16)])]
    fn table(self) -> &'static [(u16, u16, u16)] {
        match self {
            Kind::Ctype1 => &CTYPE1,
            Kind::Ctype2 => &CTYPE2,
            Kind::Ctype3 => &CTYPE3,
        }
    }
}

/// 写しの向き。
#[derive(Clone, Copy)]
enum Case {
    /// LCMAP_LOWERCASE。
    Lower,
    /// LCMAP_UPPERCASE。
    Upper,
}

/// 値の続きの表で単位 `unit` の値。
///
/// # 契約
/// - 前: `table` は 0000 から FFFF まで隙間の無い続き (build/ctype.rs が確かめる) @caller
/// - 後: `unit` を含む続きの値 (続きが無ければ 0) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&[(u16, u16, u16)], u16) -> u16)]
fn look(table: &[(u16, u16, u16)], unit: u16) -> u16 {
    let index = table.partition_point(|&(_, end, _)| end < unit);
    table.get(index).map_or(0, |&(_, _, value)| value)
}

/// 単位 `unit` の CT_CTYPE3 の値。
///
/// # 契約
/// - 後: 実機で測った CT_CTYPE3 の値 @test(sake::guests ctype::the_default_host_matches_windows) @test(sake::guests compcheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> u16)]
pub(in crate::win) fn ctype3(unit: u16) -> u16 {
    look(&CTYPE3, unit)
}

/// 単位 `unit` の写し。
///
/// # 契約
/// - 後: 実機で測った写し (変わらない単位はそのまま) @test(sake::guests casemap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Case, u16) -> u16)]
fn map(case: Case, unit: u16) -> u16 {
    let table: &[(u16, u16)] = match case {
        Case::Lower => &LOWER,
        Case::Upper => &UPPER,
    };
    table.binary_search_by_key(&unit, |&(from, _)| from).ok().and_then(|index| table.get(index)).map_or(unit, |&(_, to)| to)
}

/// 単位 `unit` の小文字 (LCMAP_LOWERCASE、測った全てのロケールで同じ)。
///
/// # 契約
/// - 後: 実機で測った LCMAP_LOWERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests charlower::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> u16)]
pub(in crate::win) fn lower(unit: u16) -> u16 {
    map(Case::Lower, unit)
}

/// 単位 `unit` の大文字 (LCMAP_UPPERCASE。ファイルの名前の照合も同じ表: NTFS は名前の単位をこの写しで
/// 大文字にして比べる。guest/namecase.golden)。
///
/// 篩型で絞らない: 単位も写しも 16 ビットの全ての値をとる
///
/// # 契約
/// - 後: 実機で測った LCMAP_UPPERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests namecase::the_default_host_matches_windows)
#[flux_rs::sig(fn(u16) -> u16)]
pub(crate) fn upper(unit: u16) -> u16 {
    map(Case::Upper, unit)
}

/// 入力の長さの引数。0 は呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 前: `value` は 0 でない @caller
/// - 拒む: -2 より小さい長さは `Unsupported`
/// - 後: -1 と -2 は終わりの 0 まで (実機で同じと測った)、正の数はその数 @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<Length, End>)]
fn length(api: &'static str, value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -2 | -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported(api, Kernel32Case::InputLengthBelowMinus2)),
    }
}

/// 二つの範囲 `[a, a + a_len)` と `[b, b + b_len)` (バイト) が重なるか。
///
/// # 契約
/// - 後: 共に 0 でない長さで、重なる所があれば真
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, usize, u32, usize) -> bool)]
fn overlaps(a: u32, a_len: usize, b: u32, b_len: usize) -> bool {
    let (a, b) = (u64::from(a), u64::from(b));
    let (a_end, b_end) = (a.saturating_add(u64::try_from(a_len).unwrap_or(u64::MAX)), b.saturating_add(u64::try_from(b_len).unwrap_or(u64::MAX)));
    a_len != 0 && b_len != 0 && a < b_end && b < a_end
}

/// 単位の列をゲストへ書く (little endian)。書けなければ `false`。
///
/// # 契約
/// - 拒む: 書けなければ `Ok(false)`。kome の失敗は `End`
/// - 後: `at` から `units` を書いた @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, &[u16]) -> Result<bool, End>)]
fn write_units(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32, units: &[u16]) -> Result<bool, End> {
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_fault()?.is_ok())
}

/// 測った誤りの一つ。二つ以上なら、実機で順を測っていないので止める。
///
/// # 契約
/// - 拒む: 二つ以上の誤りなら `Unsupported`
/// - 後: 誤りが無ければ `None`、一つならその最後のエラー @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[(bool, WinError)]) -> Result<Option<WinError>, End>)]
fn one_error(api: &'static str, errors: &[(bool, WinError)]) -> Result<Option<WinError>, End> {
    let mut first = None;
    for &(holds, error) in errors {
        if !holds {
            continue;
        }
        if first.is_some() {
            return Err(unsupported(api, Kernel32Case::UnmeasuredErrorPair));
        }
        first = Some(error);
    }
    Ok(first)
}

/// # 契約
/// - 拒む: 測っていない種類、-2 より小さい長さ、測っていない誤りの組、読めない・書けないメモリ、一部だけ重なる入れ物なら `End`
/// - 後: 列の単位ごとに実機で測った種類の値を書いて TRUE (長さ -1・-2 は終わりの 0 まで、0 の値も書く。最後のエラーは変えない)。NULL の列・NULL の出力先・長さ 0・列と同じ出力先は FALSE と ERROR_INVALID_PARAMETER、測った誤った種類 (0・3・5・6・7・8・0x10) は FALSE と ERROR_INVALID_FLAGS (何も書かない) @test(sake::guests ctype::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_string_type_w(ctx: &mut Ctx<'_, '_, Kernel32>, (kind, text, len, types): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetStringTypeW";
    let known = match kind {
        1 => Some(Kind::Ctype1),
        2 => Some(Kind::Ctype2),
        4 => Some(Kind::Ctype3),
        _ if BAD_TYPES.contains(&kind) => None,
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredKind)),
    };
    let invalid = [
        (text == 0, WinError::INVALID_PARAMETER),
        (types == 0, WinError::INVALID_PARAMETER),
        (len == 0, WinError::INVALID_PARAMETER),
        (text != 0 && text == types, WinError::INVALID_PARAMETER),
        (known.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(API, &invalid)? {
        return ctx.fail(error, 0);
    }
    let kind = known.ok_or(crate::win::state("確かめた種類"))?;
    let units = read_units(ctx.process(), ctx.env(), text, length(API, len)?)?.ok_or(unsupported(API, Kernel32Case::UnreadableWritableMemory))?;
    let bytes = units.len().saturating_mul(2);
    if overlaps(text, bytes, types, bytes) {
        return Err(unsupported(API, Kernel32Case::PartlyOverlappingBuffers));
    }
    let values: Vec<u16> = units.iter().map(|&unit| look(kind.table(), unit)).collect();
    if !write_units(ctx, types, &values)? {
        return Err(unsupported(API, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 測っていないフラグ (LCMAP_TITLECASE などの組) とロケール、-2 より小さい長さ、大きさを問わない 0 の入れ物、測っていない誤りの組、読めない・書けないメモリ、一部だけ重なる入れ物なら `End`
/// - 後: 列 (長さ -1・-2 は終わりの 0 まで、0 も含む) の単位ごとに実機で測った写しをして、入れ物の長さ 0 なら要る数を、他は書いた数を返す (最後のエラーは変えない。列と同じ入れ物も書ける)。入れ物が足りなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER。NULL の列・長さ 0・負の入れ物の長さ・NULL の入れ物・測った誤ったロケール (0x12345) は 0 と ERROR_INVALID_PARAMETER、測った誤ったフラグ (0・0x80000000) は 0 と ERROR_INVALID_FLAGS @test(sake::guests casemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn lc_map_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, text, len, dest, room): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "LCMapStringW";
    let case = match flags {
        LCMAP_LOWERCASE => Some(Case::Lower),
        LCMAP_UPPERCASE => Some(Case::Upper),
        _ if BAD_FLAGS.contains(&flags) => None,
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredFlag)),
    };
    if !LOCALES.contains(&locale) && !BAD_LOCALES.contains(&locale) {
        return Err(unsupported(API, Kernel32Case::UnmeasuredLocale));
    }
    let room = room.cast_signed();
    let invalid = [
        (text == 0, WinError::INVALID_PARAMETER),
        (len == 0, WinError::INVALID_PARAMETER),
        (room < 0, WinError::INVALID_PARAMETER),
        (dest == 0 && room > 0, WinError::INVALID_PARAMETER),
        (BAD_LOCALES.contains(&locale), WinError::INVALID_PARAMETER),
        (case.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(API, &invalid)? {
        return ctx.fail(error, 0);
    }
    let case = case.ok_or(crate::win::state("確かめたフラグ"))?;
    if dest != 0 && room == 0 {
        return Err(unsupported(API, Kernel32Case::NullBufferAnySize));
    }
    let units = read_units(ctx.process(), ctx.env(), text, length(API, len)?)?.ok_or(unsupported(API, Kernel32Case::UnreadableWritableMemory))?;
    let mapped: Vec<u16> = units.iter().map(|&unit| map(case, unit)).collect();
    let count = u32::try_from(mapped.len()).map_err(|_| unsupported(API, Kernel32Case::SequenceOver4GiB))?;
    let Ok(room) = usize::try_from(room) else { return Err(unsupported(API, Kernel32Case::SequenceOver4GiB)) };
    if room == 0 {
        return Ok(Reply::Return(count));
    }
    if room < mapped.len() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let bytes = mapped.len().saturating_mul(2);
    if dest != text && overlaps(text, bytes, dest, bytes) {
        return Err(unsupported(API, Kernel32Case::PartlyOverlappingBuffers));
    }
    if !write_units(ctx, dest, &mapped)? {
        return Err(unsupported(API, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(count))
}

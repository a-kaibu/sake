//! 文字の種類と大文字・小文字の写し (kernel32 の `GetStringTypeW`・`LCMapStringW`・`LCMapStringEx`)。
//!
//! 表は Windows 実機で測った UTF-16 の全ての単位 (0000..FFFF) の CT_CTYPE1・CT_CTYPE2・CT_CTYPE3 の値と、
//! LCMAP_LOWERCASE・LCMAP_UPPERCASE の写し (guest/ctype.golden から build/ctype.rs が作る)。一単位ずつ引き、
//! サロゲートも一単位として引く (実機で 256 単位ずつ問うた値と一単位ずつ問うた値が同じ)。写しは測った
//! ロケール (0・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・英語 0x409・日本語 0x411) で同じ。
//! MSVC6 の C 実行時ライブラリは起動で、ANSI コードページの 256 バイトを UTF-16 にして種類と写しを引く。
//! Visual C++ 2015 以後の C 実行時ライブラリは同じ写しを LCMapStringEx に地域の名前 (GetUserDefaultLocaleName) で問う。
//! 測った名前の写しは全ての単位で 0x411 と同じ (guest/lcmapex.golden の ex.*)。

pub(super) mod ansi;

use sake_num::{Absent, OrAbsent as _};

use crate::win::args::{DataLength, Flags, LocaleNumber, Number, Reserved};
use self::ansi::get_string_type_a;

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::codepage::{Length, read_units};
use crate::win::Reply;
use crate::end::End;
use crate::guest::{Va, overlaps};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

include!(concat!(env!("OUT_DIR"), "/ctype_table.rs"));

/// 文字の種類と写しの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetStringTypeA", get_string_type_a),
    api!(Kernel32, "GetStringTypeExA", portable get_string_type_a),
    api!(Kernel32, "GetStringTypeExW", portable get_string_type_ex_w),
    api!(Kernel32, "GetStringTypeW", portable get_string_type_w),
    api!(Kernel32, "LCMapStringEx", lc_map_string_ex),
    api!(Kernel32, "LCMapStringW", portable lc_map_string_w),
];

/// CT_CTYPE3 の C3_NONSPACING (非スペーシング文字)。
pub const C3_NONSPACING: u16 = 0x1;
/// CT_CTYPE3 の C3_KATAKANA (片仮名)。
pub const C3_KATAKANA: u16 = 0x10;
/// CT_CTYPE3 の C3_HIRAGANA (平仮名)。
pub const C3_HIRAGANA: u16 = 0x20;
/// CT_CTYPE3 の C3_HIGHSURROGATE (上位のサロゲート)。
pub const C3_HIGHSURROGATE: u16 = 0x800;
/// CT_CTYPE3 の C3_ALPHA。
pub const C3_ALPHA: u16 = 0x8000;
/// 実機で ERROR_INVALID_FLAGS と測った GetStringTypeW の種類。
const BAD_TYPES: [u32; 7] = [0, 3, 5, 6, 7, 8, 0x10];
/// LCMAP_LOWERCASE・LCMAP_UPPERCASE。
const LCMAP_LOWERCASE: u32 = 0x100;
const LCMAP_UPPERCASE: u32 = 0x200;
/// 実機で ERROR_INVALID_FLAGS と測った LCMapStringW のフラグ。
const BAD_FLAGS: [u32; 2] = [0, 0x8000_0000];
/// 写しが 0x411 と同じと測ったロケール。
const LOCALES: [u32; 5] = [0, 0x400, 0x409, 0x411, 0x800];
/// LCMapStringEx で測った地域の名前 (ASCII の大文字と小文字を区別しない。guest/lcmapex.golden の ex.EN-us)。
/// どれも写しは 0x411 と同じで、知らない形の名前 (xx-ZZ) も誤りにならない (call.bad_name)。
const LOCALE_NAMES: [&str; 7] = ["en-US", "ja-JP", "!x-sys-default-locale", "", "xx-ZZ", "ja", "en"];
/// 測った並べ方のハンドル (0 の他は 1 が ERROR_INVALID_PARAMETER)。
const BAD_SORT_HANDLE: u32 = 1;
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
fn look(table: &[(u16, u16, u16)], unit: u16) -> u16 {
    let index = table.partition_point(|&(_, end, _)| end < unit);
    table.get(index).map(|&(_, _, value)| value).absent(Absent::PastEnd, 0)
}

/// 単位 `unit` の CT_CTYPE1 の値。
///
/// # 契約
/// - 後: 実機で測った CT_CTYPE1 の値 @test(sake::guests ctype::the_default_host_matches_windows) @test(sake::guests chartype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn ctype1(unit: u16) -> u16 {
    look(&CTYPE1, unit)
}

/// 単位 `unit` の CT_CTYPE3 の値。
///
/// # 契約
/// - 後: 実機で測った CT_CTYPE3 の値 @test(sake::guests ctype::the_default_host_matches_windows) @test(sake::guests compcheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn ctype3(unit: u16) -> u16 {
    look(&CTYPE3, unit)
}

/// 単位 `unit` の写し。
///
/// # 契約
/// - 後: 実機で測った写し (変わらない単位はそのまま) @test(sake::guests casemap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
fn map(case: Case, unit: u16) -> u16 {
    // ASCII の写しは英字だけ (guest/casemap.golden)。文字列のほとんどなので表を引かない。
    if let Ok(byte) = u8::try_from(unit)
        && byte.is_ascii()
    {
        return u16::from(match case {
            Case::Lower => byte.to_ascii_lowercase(),
            Case::Upper => byte.to_ascii_uppercase(),
        });
    }
    let table: &[(u16, u16)] = match case {
        Case::Lower => &LOWER,
        Case::Upper => &UPPER,
    };
    table.binary_search_by_key(&unit, |&(from, _)| from).ok().and_then(|index| table.get(index)).map(|&(_, to)| to).absent(Absent::PastEnd, unit)
}

/// 単位 `unit` の小文字 (LCMAP_LOWERCASE、測った全てのロケールで同じ)。
///
/// # 契約
/// - 後: 実機で測った LCMAP_LOWERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests charlower::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn lower(unit: u16) -> u16 {
    map(Case::Lower, unit)
}

/// 単位 `unit` の大文字 (LCMAP_UPPERCASE。ファイルの名前の照合も同じ表: NTFS は名前の単位をこの写しで
/// 大文字にして比べる。guest/namecase.golden)。
///
/// 篩型で絞らない: 単位も写しも 16 ビットの全ての値をとる
///
/// # 契約
/// - 後: 実機で測った LCMAP_UPPERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests namecase::the_default_host_matches_windows)
#[must_use]
pub fn upper(unit: u16) -> u16 {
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
fn length(api: &'static str, value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -2 | -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported(api, Kernel32Case::InputLengthBelowMinus2)),
    }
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
    let bytes: Vec<u8> = crate::guest::le_bytes(units);
    Ok(abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_fault()?.is_ok())
}

/// 測った誤りの一つ。二つ以上なら、実機で順を測っていないので止める。
///
/// # 契約
/// - 拒む: 二つ以上の誤りなら `Unsupported`
/// - 後: 誤りが無ければ `None`、一つならその最後のエラー @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_string_type_w(ctx: &mut Ctx<'_, '_, Kernel32>, (kind, text, len, types): (Number, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetStringTypeW";
    let known = match kind.0 {
        1 => Some(Kind::Ctype1),
        2 => Some(Kind::Ctype2),
        4 => Some(Kind::Ctype3),
        _ if BAD_TYPES.contains(&kind.0) => None,
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredKind)),
    };
    let invalid = [
        (text.get() == 0, WinError::INVALID_PARAMETER),
        (types.get() == 0, WinError::INVALID_PARAMETER),
        (len.0 == 0, WinError::INVALID_PARAMETER),
        (text.get() != 0 && text == types, WinError::INVALID_PARAMETER),
        (known.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(API, &invalid)? {
        return ctx.fail(error, 0);
    }
    let kind = known.ok_or(crate::win::state("確かめた種類"))?;
    let units = read_units(ctx.process(), ctx.env(), text.get(), length(API, len.0)?)?.ok_or(unsupported(API, Kernel32Case::UnreadableWritableMemory))?;
    let bytes = units.len().saturating_mul(2);
    if overlaps(sake_mem::guest::Extent { at: text.get(), len: bytes }, sake_mem::guest::Extent { at: types.get(), len: bytes }) {
        return Err(unsupported(API, Kernel32Case::PartlyOverlappingBuffers));
    }
    let values: Vec<u16> = units.iter().map(|&unit| look(kind.table(), unit)).collect();
    if !write_units(ctx, types.get(), &values)? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn lc_map_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, text, len, dest, room): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    map_case(ctx, "LCMapStringW", locale.0, flags.0, Strings { text: text.get(), len: len.0, dest: dest.get(), room: room.0 })
}

/// `GetStringTypeExW(地域, 種類, 列, 長さ, 出力先)`。
///
/// # 契約
/// - 拒む: [`LOCALES`] の外の地域と、[`get_string_type_w`] の拒むものは `End`
/// - 後: [`get_string_type_w`] と同じ @test(sake::guests x64text::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Number, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_string_type_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, kind, text, len, types): (LocaleNumber, Number, Va, DataLength, Va)) -> Result<Reply, End> {
    if !LOCALES.contains(&locale.0) {
        return Err(unsupported("GetStringTypeExW", Kernel32Case::UnmeasuredLocale));
    }
    get_string_type_w(ctx, (kind, text, len, types))
}

/// LCMapStringW・LCMapStringEx の元と先の列。
#[derive(Clone, Copy, Debug)]
struct Strings {
    /// 元の列。
    text: u32,
    /// 元の長さ (-1・-2 は終わりの 0 まで)。
    len: u32,
    /// 先の入れ物。
    dest: u32,
    /// 先の入れ物の大きさ (単位)。
    room: u32,
}

/// LCMapStringW の手順 (LCMapStringEx は名前から引いたロケールで同じ)。
///
/// # 契約
/// - 拒む: [`lc_map_string_w`] と同じ
/// - 後: [`lc_map_string_w`] と同じ @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests lcmapex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32, Strings) -> Result<Reply, End>)]
fn map_case(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, locale: u32, flags: u32, strings: Strings) -> Result<Reply, End> {
    let Strings { text, len, dest, room } = strings;
    let case = match flags {
        LCMAP_LOWERCASE => Some(Case::Lower),
        LCMAP_UPPERCASE => Some(Case::Upper),
        _ if BAD_FLAGS.contains(&flags) => None,
        _ => return Err(unsupported(api, Kernel32Case::UnmeasuredFlag)),
    };
    if !LOCALES.contains(&locale) && !BAD_LOCALES.contains(&locale) {
        return Err(unsupported(api, Kernel32Case::UnmeasuredLocale));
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
    if let Some(error) = one_error(api, &invalid)? {
        return ctx.fail(error, 0);
    }
    let case = case.ok_or(crate::win::state("確かめたフラグ"))?;
    if dest != 0 && room == 0 {
        return Err(unsupported(api, Kernel32Case::NullBufferAnySize));
    }
    let units = read_units(ctx.process(), ctx.env(), text, length(api, len)?)?.ok_or(unsupported(api, Kernel32Case::UnreadableWritableMemory))?;
    let mapped: Vec<u16> = units.iter().map(|&unit| map(case, unit)).collect();
    let count = u32::try_from(mapped.len()).map_err(|_| unsupported(api, Kernel32Case::SequenceOver4GiB))?;
    let Ok(room) = usize::try_from(room) else { return Err(unsupported(api, Kernel32Case::SequenceOver4GiB)) };
    if room == 0 {
        return Ok(Reply::Return(count));
    }
    if room < mapped.len() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let bytes = mapped.len().saturating_mul(2);
    if dest != text && overlaps(sake_mem::guest::Extent { at: text, len: bytes }, sake_mem::guest::Extent { at: dest, len: bytes }) {
        return Err(unsupported(api, Kernel32Case::PartlyOverlappingBuffers));
    }
    if !write_units(ctx, dest, &mapped)? {
        return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(count))
}

/// 地域の名前 `name` を測ったか (ASCII の大文字と小文字を区別しない)。
///
/// # 契約
/// - 後: [`LOCALE_NAMES`] のどれかと ASCII の大文字と小文字を除いて同じなら真 @test(sake::guests lcmapex::the_default_host_matches_windows) @kani(lcmapex_measured_names)
///
/// 篩型で絞らない: 名前はどの文字列でも (表と比べるだけ)
fn measured_locale_name(name: &[u8]) -> bool {
    LOCALE_NAMES.iter().any(|known| known.as_bytes().eq_ignore_ascii_case(name))
}

/// `LCMapStringEx(名前, 旗, 元, 元の長さ, 先, 先の大きさ, 版の情報, 予約, 並べ方のハンドル)`。
///
/// # 契約
/// - 拒む: 測っていない地域の名前、大きさの欄が 0 でない版の情報、1 でない並べ方のハンドルと、[`lc_map_string_w`] の拒むものは `End`
/// - 後: NULL (利用者の既定) と測った名前は [`lc_map_string_w`] の 0x411 と同じ写しと誤り。予約は見ない。大きさの欄が 0 の版の情報は何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER、並べ方のハンドル 1 は 0 と ERROR_INVALID_PARAMETER @test(sake::guests lcmapex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags, Va, DataLength, Va, DataLength, Number, Reserved, Number)) -> Result<Reply, End>)]
fn lc_map_string_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (name, flags, text, len, dest, room, version, _reserved, sort): (Va, Flags, Va, DataLength, Va, DataLength, Number, Reserved, Number)) -> Result<Reply, End> {
    const API: &str = "LCMapStringEx";
    if name.get() != 0 {
        let named = match super::library::read_wide_name(ctx, API, name)? {
            Ok(named) => named,
            Err(reply) => return Ok(reply),
        };
        if !measured_locale_name(named.as_bytes()) {
            return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleName));
        }
    }
    if version.0 != 0 {
        let size = match ctx.read_or_raise::<[u8; 4]>(Va::new(version.0))? {
            Ok(bytes) => u32::from_le_bytes(bytes),
            Err(reply) => return Ok(reply),
        };
        if size != 0 {
            return Err(unsupported(API, Kernel32Case::UnmeasuredVersionInfo));
        }
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    match sort.0 {
        0 => {}
        BAD_SORT_HANDLE => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredSortHandle)),
    }
    map_case(ctx, API, 0x411, flags.0, Strings { text: text.get(), len: len.0, dest: dest.get(), room: room.0 })
}

#[cfg(kani)]
mod proofs;

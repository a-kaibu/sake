//! kernel32 の CompareStringA・CompareStringW・lstrcmpA・lstrcmpiA・lstrcmpW・lstrcmpiW・LCMapStringA (LCMAP_SORTKEY)。
//!
//! Windows 実機 (guest/krkrboot.golden・guest/trialmisc.golden・guest/sortkey.golden) で測った規則: LOCALE_USER_DEFAULT で、
//! 比べ方が NORM_IGNORECASE と SORT_STRINGSORT (guest/stringsort.ja-golden) の組なら、二つの列を並べ方のキー (sortkey.rs) の順に比べる (同じバイトの列は CSTR_EQUAL)。
//! プロセスで最初の比べる呼び出し (CompareStringA・lstrcmpA・lstrcmpiA) は最後のエラーを 0 (ERROR_SUCCESS) にし、それより後の
//! 呼び出しは変えない。lstrcmpiA は NORM_IGNORECASE の順で -1・0・1 を返し、NULL の列は空の列より前 (両方 NULL は 0) で
//! 最後のエラーを ERROR_INVALID_PARAMETER にする。W 版は同じ文字の A 版と同じ答え (guest/cmpw.golden)。

use sake_save::Save;
use crate::win::args::{DataLength, Flags, LocaleNumber};
use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, state};
use crate::guest::Va;
use crate::win::kernel32::ctype::ansi::{Mapping, map_bytes};
use sake_kernel32_core::sortkey::{PLAIN_FLAGS, Pair, Rules, compare_keys, sort_key};
use crate::win::kernel32::sortkey::{code_page, page};
use std::cmp::Ordering;
use crate::win::encoding::Encoding;
use crate::run::CodePage;
use crate::win::kernel32::codepage::{Length, ansi, read_bytes, read_units, wide};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 文字列を比べる関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CompareStringA", compare_string_a),
    api!(Kernel32, "CompareStringW", portable compare_string_w),
    api!(Kernel32, "LCMapStringA", portable lc_map_string_a),
    api!(Kernel32, "lstrcmpA", lstrcmp_a),
    api!(Kernel32, "lstrcmpiA", portable lstrcmpi_a),
    api!(Kernel32, "lstrcmpW", portable lstrcmp_w),
    api!(Kernel32, "lstrcmpiW", portable lstrcmpi_w),
];

/// LOCALE_USER_DEFAULT。
const LOCALE_USER_DEFAULT: u32 = 0x0400;
/// LOCALE_SYSTEM_DEFAULT。
const LOCALE_SYSTEM_DEFAULT: u32 = 0x0800;
/// LCMAP_SORTKEY。
const LCMAP_SORTKEY: u32 = 0x400;

/// CSTR_LESS_THAN・CSTR_EQUAL・CSTR_GREATER_THAN。
///
/// # 契約
/// - 後: 前なら 1、同じなら 2、後なら 3 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 順の三つの値は列挙で決まる
#[flux_rs::sig(fn(Ordering) -> u32{v: 1 <= v && v <= 3})]
#[must_use]
pub const fn cstr(order: Ordering) -> u32 {
    match order {
        Ordering::Less => 1,
        Ordering::Equal => 2,
        Ordering::Greater => 3,
    }
}

/// lstrcmpiA の -1・0・1。
///
/// # 契約
/// - 後: 前なら -1、同じなら 0、後なら 1 @test(sake::guests trialmisc::the_default_host_matches_windows)
///
/// 篩型で絞らない: -1 は u32 の 0xFFFFFFFF で返す
const fn signed(order: Ordering) -> u32 {
    match order {
        Ordering::Less => u32::MAX,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// プロセスで最初の比べる呼び出しなら、最後のエラーを 0 にする。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 並べ方を準備済みにする。準備していなかったなら最後のエラーを 0 にして真 @test(the_krkrboot_scenario_translated_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備済みにした後、最後のエラーを書く途中で止まる
pub fn first_compare(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<bool, End> {
    let first = ctx.dll().sorting == Sorting::Unready;
    if first {
        ctx.dll_mut().sorting = Sorting::Ready;
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(first)
}

/// 並べ方の準備 (プロセスで最初の CompareStringA が最後のエラーを 0 にする、guest/krkrboot.golden の compare.same)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Sorting {
    /// まだ比べていない。
    #[default]
    #[save(1)]
    Unready,
    /// 一度比べた。
    #[save(2)]
    Ready,
}

/// 比べる長さの引数。
///
/// # 契約
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、0 以上はその数 @test(the_krkrboot_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
fn length(api: &'static str, value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count >= 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported(api, Kernel32Case::LengthBelowMinus1)),
    }
}

/// 比べる文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`
/// - 後: `len` のバイト (-1 なら終わりの 0 の前まで) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Vec<u8>, End>)]
fn text(ctx: &mut Ctx<'_, '_, Kernel32>, at: u32, len: u32) -> Result<Vec<u8>, End> {
    text_for(ctx, "CompareStringA", at, len)
}

/// `api` の比べる文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 拒む: -1 より小さい長さと読めない文字列は `api` の `Unsupported`
/// - 後: `len` のバイト (-1 なら終わりの 0 の前まで) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests sortkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地と長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn text_for(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32, len: u32) -> Result<Vec<u8>, End> {
    let len = length(api, len)?;
    let mut bytes = read_bytes(ctx.process(), ctx.env(), at, len)?.ok_or(unsupported(api, Kernel32Case::UnreadableString))?;
    if matches!(len, Length::Terminated) {
        bytes.pop();
    }
    Ok(bytes)
}

/// # 契約
/// - 拒む: LOCALE_USER_DEFAULT の他の地域、NORM_IGNORECASE・SORT_STRINGSORT の他の比べ方、-1 より小さい長さ、読めない文字列、測っていない文字 (sortkey.rs) を含む違う列は `Unsupported`
/// - 後: キーの順の CSTR_LESS_THAN・CSTR_EQUAL・CSTR_GREATER_THAN。プロセスで最初の呼び出しなら最後のエラーを 0 にする (guest/krkrboot.golden の compare.*) @test(sake::guests stringsort_matches_japanese_windows) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn compare_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, first, first_len, second, second_len): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "CompareStringA";
    if locale.0 != LOCALE_USER_DEFAULT {
        return Err(unsupported(API, Kernel32Case::OtherLocale));
    }
    let rules = Rules::of(flags.0, page(ctx.core().code_page)).ok_or(unsupported(API, Kernel32Case::OtherCompareFlags))?;
    let first = text(ctx, first.get(), first_len.0)?;
    let second = text(ctx, second.get(), second_len.0)?;
    let order = order_of(&first, &second, rules).ok_or(unsupported(API, Kernel32Case::UnmeasuredSortBytes))?;
    first_compare(ctx)?;
    Ok(Reply::Return(cstr(order)))
}

/// `CompareStringW(地域, 旗, 一つ目, 長さ, 二つ目, 長さ)`。
///
/// # 契約
/// - 拒む: 測っていない地域、-1 より小さい長さ、読めない文字列、並べ方を測っていない文字、誤った旗と NULL の組は `Unsupported`
/// - 後: [`linguistic_order`] の順の CSTR_LESS_THAN・CSTR_EQUAL・CSTR_GREATER_THAN。NULL の列は 0 と ERROR_INVALID_PARAMETER、受け取らない旗は 0 と ERROR_INVALID_FLAGS。プロセスで最初の比べる呼び出しなら最後のエラーを 0 にする @test(sake::guests x64text::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn compare_string_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, first, first_len, second, second_len): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "CompareStringW";
    if !(locale.0 == LOCALE_USER_DEFAULT || locale.0 == LOCALE_SYSTEM_DEFAULT || sorts_as_default(locale.0)) {
        return Err(unsupported(API, Kernel32Case::OtherLocale));
    }
    let code_page = ctx.core().code_page;
    let missing = first.get() == 0 || second.get() == 0;
    if Rules::linguistic(flags.0, page(code_page)).is_none() {
        if missing {
            return Err(unsupported(API, Kernel32Case::UnmeasuredErrorPair));
        }
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    if missing {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let first = counted_units(ctx, API, first.get(), first_len.0)?;
    let second = counted_units(ctx, API, second.get(), second_len.0)?;
    let order = match linguistic_order(&first, &second, flags.0, code_page) {
        Ok(order) => order,
        Err(Unordered::Flags | Unordered::Unmeasured) => return Err(unsupported(API, Kernel32Case::UnmeasuredSortBytes)),
    };
    first_compare(ctx)?;
    Ok(Reply::Return(cstr(order)))
}

/// `api` の比べる UTF-16 の文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 拒む: -1 より小さい長さと読めない文字列は `api` の `Unsupported`
/// - 後: `len` の単位 (-1 なら終わりの 0 の前まで) @test(sake::guests x64text::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, u32) -> Result<Vec<u16>, End>)]
fn counted_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32, len: u32) -> Result<Vec<u16>, End> {
    let len = length(api, len)?;
    let mut units = read_units(ctx.process(), ctx.env(), at, len)?.ok_or(unsupported(api, Kernel32Case::UnreadableString))?;
    if matches!(len, Length::Terminated) {
        units.pop();
    }
    Ok(units)
}

/// `lstrcmpiA(一つ目, 二つ目)`。
///
/// # 契約
/// - 拒む: 読めない文字列、測っていない文字 (sortkey.rs) を含む違う列は `Unsupported`
/// - 後: NORM_IGNORECASE のキーの順の -1・0・1。NULL は空の列より前 (両方 NULL は 0) で最後のエラーを ERROR_INVALID_PARAMETER にする。プロセスで最初の比べる呼び出しなら最後のエラーを 0 にする @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn lstrcmpi_a(ctx: &mut Ctx<'_, '_, Kernel32>, (first, second): (Va, Va)) -> Result<Reply, End> {
    lstrcmp_with(ctx, "lstrcmpiA", Encoding::Ansi, (first, second), true)
}

/// `lstrcmpA(一つ目, 二つ目)` — 大文字と小文字を区別する CompareStringA(LOCALE_USER_DEFAULT, 0) の答えから 2 を引いた値
/// (Windows 実機 guest/lstrcmpa.golden: 小文字は大文字より前、ハイフンとアポストロフィは後ろに回り、空白は前)。
///
/// # 契約
/// - 拒む: 読めない文字列、0x00 か ASCII でないバイトを含む違う列は `Unsupported`
/// - 後: 区別するキーの順の -1・0・1。NULL は空の列より前 (両方 NULL は 0) で最後のエラーを ERROR_INVALID_PARAMETER にする。プロセスで最初の比べる呼び出しなら最後のエラーを 0 にする @test(sake::guests lstrcmpa::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn lstrcmp_a(ctx: &mut Ctx<'_, '_, Kernel32>, (first, second): (Va, Va)) -> Result<Reply, End> {
    lstrcmp_with(ctx, "lstrcmpA", Encoding::Ansi, (first, second), false)
}

/// # 契約
/// - 拒む: [`lstrcmp_with`] の拒む文字列なら `End`
/// - 後: 大文字と小文字を区別するキーの順の、W 版の [`lstrcmp_with`] の答え @test(sake::guests cmpw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn lstrcmp_w(ctx: &mut Ctx<'_, '_, Kernel32>, texts: (Va, Va)) -> Result<Reply, End> {
    lstrcmp_with(ctx, "lstrcmpW", Encoding::Wide, texts, false)
}

/// # 契約
/// - 拒む: [`lstrcmp_with`] の拒む文字列なら `End`
/// - 後: NORM_IGNORECASE のキーの順の、W 版の [`lstrcmp_with`] の答え @test(sake::guests cmpw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn lstrcmpi_w(ctx: &mut Ctx<'_, '_, Kernel32>, texts: (Va, Va)) -> Result<Reply, End> {
    lstrcmp_with(ctx, "lstrcmpiW", Encoding::Wide, texts, true)
}

/// 二つのバイト列の並べ方の順。
///
/// # 契約
/// - 拒む: 測っていない文字を含む違う列なら `None`
/// - 後: 同じ列は `Equal`、他はキーの順 @test(sake::guests lstrcmpa::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
fn order_of(first: &[u8], second: &[u8], rules: Rules) -> Option<Ordering> {
    if first == second { Some(Ordering::Equal) } else { compare_keys(Pair { first, second }, rules) }
}

/// 二つの UTF-16 の列の並べ方の順。並べ方は文字で決まるので、同じ文字の ANSI のバイトの順で答える。
///
/// # 契約
/// - 拒む: 違う列に、ANSI のコードページ `rules.code_page` で表して元へ戻せない文字か、測っていない文字があれば `None`
/// - 後: 同じ列は `Equal`、他は同じ文字のバイト列の [`order_of`] @test(sake::guests cmpw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (変換して比べるだけ)
fn wide_order(first: &[u16], second: &[u16], rules: Rules) -> Option<Ordering> {
    if first == second {
        return Some(Ordering::Equal);
    }
    order_of(&exact_ansi(first, code_page(rules.code_page))?, &exact_ansi(second, code_page(rules.code_page))?, rules)
}

/// 旗の付いた比べ方で順を決められない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unordered {
    /// 受け取らない旗 (ERROR_INVALID_FLAGS)。
    Flags,
    /// 並べ方を測っていない文字か、文字と旗の組。
    Unmeasured,
}

/// 二つの UTF-16 の列の、旗 `flags` での並べ方の順 (CompareStringW の比べ方)。
///
/// # 契約
/// - 拒む: 受け取らない旗は `Flags`。[`wide_order`] の拒む文字と、ASCII でない文字と [`PLAIN_FLAGS`] の他の旗の組は `Unmeasured`
/// - 後: 0 の単位は無いものとし、他は [`Rules::linguistic`] の決まりのキーの順 @test(sake::guests varcmpkind::the_default_host_matches_windows) @test(sake::guests varcmpedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位と旗はどの値でも (比べるだけ)
pub fn linguistic_order(first: &[u16], second: &[u16], flags: u32, code_page: CodePage) -> Result<Ordering, Unordered> {
    let rules = Rules::linguistic(flags, page(code_page)).ok_or(Unordered::Flags)?;
    let weighted = |units: &[u16]| units.iter().copied().filter(|unit| *unit != 0).collect::<Vec<_>>();
    let (first, second) = (weighted(first), weighted(second));
    let foreign = first.iter().chain(&second).any(|unit| *unit > 0x7F);
    if first != second && foreign && flags & !PLAIN_FLAGS != 0 {
        return Err(Unordered::Unmeasured);
    }
    wide_order(&first, &second, rules).ok_or(Unordered::Unmeasured)
}

/// 元へ戻せる ANSI のバイト列。
///
/// # 契約
/// - 拒む: `code_page` に無い文字があれば `None`
/// - 後: `units` へ戻るバイト列 @test(sake::guests cmpw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (変換するだけ)
fn exact_ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    ansi(units, code_page).filter(|bytes| wide(bytes, code_page).as_deref() == Some(units))
}

/// `api` の 0 で終わる UTF-16 の文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 拒む: 読めない文字列は `api` の `Unsupported`
/// - 後: 終わりの 0 の前までの単位 @test(sake::guests cmpw::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Vec<u16>, End>)]
fn units_for(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32) -> Result<Vec<u16>, End> {
    let mut units = read_units(ctx.process(), ctx.env(), at, Length::Terminated)?.ok_or(unsupported(api, Kernel32Case::UnreadableString))?;
    units.pop();
    Ok(units)
}

/// lstrcmp と lstrcmpi の A 版と W 版の共通: 大文字と小文字を区別しない (`ignore_case`) か区別するキーの順で比べる。
///
/// # 契約
/// - 拒む: 読めない文字列、並べ方を測っていない文字を含む違う列、ANSI のコードページに無い文字を含む違う W 版の列は `Unsupported`
/// - 後: キーの順の -1・0・1。NULL は空の列より前 (両方 NULL は 0) で最後のエラーを ERROR_INVALID_PARAMETER にする。プロセスで最初の比べる呼び出しなら最後のエラーを 0 にする @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests lstrcmpa::the_default_host_matches_windows) @test(sake::guests cmpw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, Encoding, (Va, Va), bool) -> Result<Reply, End>)]
fn lstrcmp_with(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, encoding: Encoding, (first, second): (Va, Va), ignore_case: bool) -> Result<Reply, End> {
    if first.get() == 0 || second.get() == 0 {
        let order = (first.get() != 0).cmp(&(second.get() != 0));
        return ctx.fail(WinError::INVALID_PARAMETER, signed(order));
    }
    if ctx.core().thread_locale(ctx.thread()).is_some_and(|locale| !sorts_as_default(locale.lcid)) {
        return Err(unsupported(api, Kernel32Case::ThreadLocaleSort));
    }
    let rules = Rules { ignore_case, string_sort: false, numbers: false, ignore_symbols: false, code_page: page(ctx.core().code_page) };
    let ordered = match encoding {
        Encoding::Ansi => {
            let first = text_for(ctx, api, first.get(), u32::MAX)?;
            let second = text_for(ctx, api, second.get(), u32::MAX)?;
            order_of(&first, &second, rules)
        }
        Encoding::Wide => {
            let first = units_for(ctx, api, first.get())?;
            let second = units_for(ctx, api, second.get())?;
            wide_order(&first, &second, rules)
        }
    };
    let order = ordered.ok_or(unsupported(api, Kernel32Case::UnmeasuredSortBytes))?;
    first_compare(ctx)?;
    Ok(Reply::Return(signed(order)))
}

/// 地域 `lcid` を設定したスレッドの lstrcmp が、既定の地域と同じ並べ方か (英語・日本語・不変の地域で、並べ方の指定が無い)。
///
/// # 契約
/// - 後: 主言語が英語 9・日本語 0x11・不変 0x7F で、上の 16 ビットが 0 のとき true @test(sake::guests thrlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn sorts_as_default(lcid: u32) -> bool {
    lcid >> 16 == 0 && matches!(lcid & 0x3FF, 0x09 | 0x11 | 0x7F)
}

/// `LCMapStringA(地域, 旗, 元, 元の長さ, 先, 先の大きさ)`: LCMAP_SORTKEY のキーと、大文字・小文字の写し ([`map_bytes`])。
///
/// # 契約
/// - 拒む: 写しでは [`map_bytes`] の拒むもの。キーでは LOCALE_USER_DEFAULT の他の地域、NORM_IGNORECASE・SORT_STRINGSORT の他の旗、0 以下の先の大きさ、キーが先に収まらない、
///   読めない文字列、測っていない文字 (sortkey.rs) は `Unsupported`。先へ書けなければアクセス違反の例外
/// - 後: LCMAP_SORTKEY (と NORM_IGNORECASE・SORT_STRINGSORT) はキーを先へ書き、キーのバイトの数 (終わりの 00 を含む) を返す。他の旗は [`map_bytes`] の答え。最後のエラーは変えない @test(sake::guests stringsort_matches_japanese_windows) @test(sake::guests sortkey::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 先へ書く途中で止まる
///
/// 篩型で絞らない: 地域・旗・長さはゲストの値で、u32 の全ての値をとる (測っていない値は Unsupported)
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn lc_map_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, source, source_len, target, target_len): (LocaleNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "LCMapStringA";
    if flags.0 & LCMAP_SORTKEY == 0 {
        return map_bytes(ctx, API, Mapping { locale: locale.0, flags: flags.0, text: source.get(), len: source_len.0, dest: target.get(), room: target_len.0 });
    }
    if locale.0 != LOCALE_USER_DEFAULT {
        return Err(unsupported(API, Kernel32Case::OtherLocale));
    }
    let rules = Rules::of(flags.0 & !LCMAP_SORTKEY, page(ctx.core().code_page)).ok_or(unsupported(API, Kernel32Case::OtherMapFlags))?;
    let bytes = text_for(ctx, API, source.get(), source_len.0)?;
    let key = sort_key(&bytes, rules).ok_or(unsupported(API, Kernel32Case::UnmeasuredSortBytes))?;
    let length = u32::try_from(key.len()).map_err(|_| state("キーの長さ"))?;
    if target_len.0.cast_signed() <= 0 || length > target_len.0 {
        return Err(unsupported(API, Kernel32Case::SortKeyTargetTooSmall));
    }
    match ctx.write_or_raise(target, &key)? {
        Ok(()) => Ok(Reply::Return(length)),
        Err(reply) => Ok(reply),
    }
}

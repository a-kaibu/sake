//! コードページの変換 (kernel32 の `MultiByteToWideChar`・`WideCharToMultiByte`・`IsDBCSLeadByteEx`・
//! `GetCPInfo`)。
//!
//! 変換するのはコードページ 932・1252・65001 で、表と関数の約束は Windows 実機の出力 (guest/cp932.golden・
//! guest/western.golden・guest/utf8conv.golden) から決めた。他のコードページは、実機で有無と `CPINFO` を測ったものだけを `GetCPInfo` が答え、
//! 無いと測ったものは ERROR_INVALID_PARAMETER にする。CP_ACP と CP_THREAD_ACP は実行の設定の既定の
//! ANSI コードページ ([`crate::run::CodePage`]、`GetACP` の値) を指す。CP_OEMCP と CP_MACCP は扱わない。
//!
//! 引数の誤りの順 (実機): コードページ・NULL の列・長さ 0・負の出力の長さ・NULL の出力先は
//! どれも ERROR_INVALID_PARAMETER で、フラグの誤り (ERROR_INVALID_FLAGS) より先に調べる。
//! 変換は一文字ずつ進み、出力先へ書きながら、変換できない列 (MB_ERR_INVALID_CHARS) や入れ物の
//! 不足に出会ったところで止まる (それまでに書いた文字は残る)。

#[cfg(kani)]
mod proofs;
pub mod cp932;
mod flags;
pub mod valid;

use sake_num::Clamped;
use crate::win::args::{CharByte, CodePageNumber, DataLength, Flags};
use crate::win::cases::Kernel32Case;
use kome::ProcessId;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use self::cp932::{Encoded, Invalid};
pub(crate) use sake_kernel32_core::codepage::oem437::{oem437_byte, oem437_unit};
pub use sake_kernel32_core::codepage::western::{western, western_fit, western_unit};
use sake_kernel32_core::codepage::{utf8, western};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コードページの関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "GetACP", portable get_acp),
    api!(Kernel32, "IsDBCSLeadByte", is_dbcs_lead_byte),
    api!(Kernel32, "MultiByteToWideChar", portable multi_byte_to_wide_char),
    api!(Kernel32, "WideCharToMultiByte", portable wide_char_to_multi_byte),
    api!(Kernel32, "IsDBCSLeadByteEx", is_dbcs_lead_byte_ex),
    api!(Kernel32, "GetCPInfo", portable get_cp_info),
];

/// 変換するコードページ。
const CP932: u32 = 932;
/// CP_UTF8。
const CP_UTF8: u32 = 65001;
/// MB_ERR_INVALID_CHARS。
const MB_ERR_INVALID_CHARS: u32 = 0x8;
/// UTF-8 の MultiByteToWideChar が受ける旗 (MB_PRECOMPOSED・MB_COMPOSITE・MB_USEGLYPHCHARS は何も変えない。
/// guest/utf8conv.golden の mflag・mflag2)。
const UTF8_MB_FLAGS: u32 = MB_PRECOMPOSED | MB_COMPOSITE | MB_USEGLYPHCHARS | MB_ERR_INVALID_CHARS;
/// WC_ERR_INVALID_CHARS。
const WC_ERR_INVALID_CHARS: u32 = 0x80;
/// UTF-8 の WideCharToMultiByte が受ける旗 (WC_DISCARDNS 0x10・WC_SEPCHARS 0x20・WC_DEFAULTCHAR 0x40・
/// WC_COMPOSITECHECK 0x200・WC_NO_BEST_FIT_CHARS 0x400 は何も変えない。guest/utf8conv.golden の wflag・wflag2)。
const UTF8_WC_FLAGS: u32 = 0x10 | 0x20 | 0x40 | WC_ERR_INVALID_CHARS | 0x200 | 0x400;
/// 既定の ANSI コードページの名前 (CP_ACP・CP_THREAD_ACP)。
const ANSI_PAGES: [u32; 2] = [0, 3];
/// 既定の OEM コードページの名前 (CP_OEMCP)。
const OEM_PAGE: u32 = 1;
/// 扱わない既定のコードページの名前 (CP_MACCP)。
const MAC_PAGE: u32 = 2;
/// 英語の Windows の OEM コードページ。
const CP437: u32 = 437;

/// `MB_PRECOMPOSED`。
const MB_PRECOMPOSED: u32 = 0x1;
/// `MB_COMPOSITE`。
const MB_COMPOSITE: u32 = 0x2;
/// `MB_USEGLYPHCHARS`。
const MB_USEGLYPHCHARS: u32 = 0x4;

/// コードページの番号が指すもの。
enum Page {
    /// 932 (変換する)。
    Cp932,
    /// 実機にあると測った他のコードページ (`GetCPInfo` だけが答える)。
    Measured(&'static PageInfo),
    /// 実機に無いと測った番号。
    Missing,
}

/// `CPINFO` の中身。
#[derive(Debug, PartialEq, Eq)]
pub struct PageInfo {
    /// MaxCharSize。
    pub(crate) max_char_size: u32,
    /// DefaultChar。
    pub default_char: [u8; 2],
    /// LeadByte。
    pub(crate) lead_byte: [u8; 12],
}

include!(concat!(env!("OUT_DIR"), "/pages_table.rs"));

/// `code_page` の指す番号 (`run` は実行の設定のコードページ)。CP_ACP と CP_THREAD_ACP は ANSI、CP_OEMCP は OEM の番号。
const fn resolved(code_page: u32, run: CodePage) -> u32 {
    match code_page {
        0 | 3 => run.number(),
        OEM_PAGE => run.oem(),
        _ => code_page,
    }
}

/// `code_page` を引く ([`resolved`])。CP_MACCP と、測っていない番号は扱わない。
///
/// # 契約
/// - 拒む: CP_MACCP と、実機で測っていない番号は `Unsupported`
/// - 後: 932、測った他のコードページの CPINFO、無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
fn page(api: &'static str, code_page: u32, run: CodePage) -> Result<Page, End> {
    let code_page = resolved(code_page, run);
    if code_page == CP932 {
        return Ok(Page::Cp932);
    }
    if code_page == MAC_PAGE {
        return Err(unsupported(api, Kernel32Case::MacCodePage));
    }
    match PAGES.iter().find(|(number, _)| *number == code_page) {
        Some((_, Some(info))) => Ok(Page::Measured(info)),
        Some((_, None)) => Ok(Page::Missing),
        None => Err(unsupported(api, Kernel32Case::UnmeasuredCodePage)),
    }
}

/// 変換の関数の扱うコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    /// 932 か 1252。
    Table(CodePage),
    /// 65001 (UTF-8)。
    Utf8,
    /// 437 (英語の Windows の OEM)。
    Oem437,
    /// 実機に無いと測った番号 (ERROR_INVALID_PARAMETER)。
    Missing,
}

/// 変換の関数 (MultiByteToWideChar・WideCharToMultiByte) の引数で変換できるか。入力が NULL か長さ 0、
/// 出力の大きさが負、出力が NULL なのに大きさが正、実機に無いコードページなら ERROR_INVALID_PARAMETER の側。
///
/// # 契約
/// - 拒む: `conversion` の拒むもの
/// - 後: 変換できるならその変換、ERROR_INVALID_PARAMETER なら `None` @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
fn usable(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, code_page: u32, (source, source_len, out, out_len): (Va, DataLength, Va, DataLength)) -> Result<Option<Conversion>, End> {
    let room = out_len.0.cast_signed();
    let invalid_parameter = source.get() == 0 || source_len.0 == 0 || room < 0 || (out.get() == 0 && room > 0);
    let conversion = conversion(api, named(ctx, api, code_page)?, ctx.core().code_page)?;
    Ok((conversion != Conversion::Missing && !invalid_parameter).then_some(conversion))
}

/// 呼び出したスレッドの渡したコードページの番号の指す番号 ([`Windows::thread_page`])。
///
/// # 契約
/// - 拒む: Unicode だけの地域の CP_THREAD_ACP は `Unsupported`
/// - 後: CP_THREAD_ACP は設定した地域の ANSI コードページ、他は渡した番号 @test(sake::guests thrlocale::the_default_host_matches_windows)
fn named(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, code_page: u32) -> Result<u32, End> {
    ctx.core().thread_page(ctx.thread(), code_page).ok_or(unsupported(api, Kernel32Case::UnicodeOnlyThreadLocale))
}

/// 変換の関数の扱うコードページを引く。
///
/// # 契約
/// - 拒む: `page` の拒むものと、測った 932・1252・65001 以外のコードページは `Unsupported`
/// - 後: 932、1252、65001、実機に無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
fn conversion(api: &'static str, code_page: u32, run: CodePage) -> Result<Conversion, End> {
    let number = resolved(code_page, run);
    match page(api, code_page, run)? {
        Page::Cp932 => Ok(Conversion::Table(CodePage::Japanese)),
        Page::Measured(_) if number == CodePage::Western.number() => Ok(Conversion::Table(CodePage::Western)),
        Page::Measured(_) if number == CP437 => Ok(Conversion::Oem437),
        Page::Missing => Ok(Conversion::Missing),
        Page::Measured(_) if code_page == CP_UTF8 => Ok(Conversion::Utf8),
        Page::Measured(_) => Err(unsupported(api, Kernel32Case::ConversionOtherThan932)),
    }
}

/// 既定の ANSI コードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 実行の設定の既定の ANSI コードページ (932 か 1252) @test(sake::guests acp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_acp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.core().code_page.number()))
}

/// 入力の長さ (`-1` は終わりの 0 まで、終わりの 0 を含む)。
#[derive(Clone, Copy, Debug)]
pub enum Length {
    /// 終わりの 0 まで (終わりの 0 を含む)。
    Terminated,
    /// この数だけ。
    Counted(u32),
}

/// 入力の長さの引数。0 は呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 前: `value` は 0 でない @caller
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、正の数はその数 @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
pub(in crate::win::kernel32) fn length(api: &'static str, value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported(api, Kernel32Case::InputLengthBelowMinus1)),
    }
}

/// 一文字ずつ書いた結果。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Written {
    /// 全てを書けた (または大きさを問われて、要る数を数えた)。
    Done(Vec<u16>),
    /// 変換できない列で止まった (書いた分)。
    Untranslatable(Vec<u16>),
    /// 入れ物が足りずに止まった (書いた分)。
    Short(Vec<u16>),
}

/// MultiByteToWideChar のフラグの意味。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decoding {
    /// 変換できない列の扱い (MB_ERR_INVALID_CHARS)。
    pub(crate) invalid: Invalid,
    /// 濁点・半濁点などの付いた文字を二つに分ける (MB_COMPOSITE)。
    pub(crate) composite: bool,
}

/// コードページ `page` の列を、`capacity` 個 (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
///
/// 実機の順: 入れ物が埋まっていて列が残っていれば、次の文字を読む前に足りない (その文字が変換
/// できなくても)。MB_COMPOSITE で二つに分けた文字が入れ物の境目にかかると、入る方だけを書き、
/// それが列の最後の文字なら成功する。最後でないときは、1252 は足りず、932 は実機の結果を測っていないので `None`。
///
/// # 契約
/// - 拒む: MB_COMPOSITE で分けた 932 の文字が、列の途中で入れ物の境目にかかるなら `None`
/// - 後: 実機と同じ順 (入れ物が埋まって列が残れば次の文字を読む前に足りない、変換できない列で止まる) で書いた文字と止まった理由 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(crate) fn decode_into(bytes: &[u8], page: CodePage, how: Decoding, capacity: Option<usize>) -> Option<Written> {
    let mut out = Vec::new();
    let mut rest = bytes;
    // 残りの切れ端の型紙 (`[first, tail @ ..]`) は Flux が扱えないので、`split_first` で分ける。
    while let Some((first, tail)) = rest.split_first() {
        let room = capacity.map(|room| room.saturating_sub(out.len()));
        if room == Some(0) {
            return Some(Written::Short(out));
        }
        let (unit, next, split) = match page {
            CodePage::Western => {
                let unit = western_unit(*first);
                (unit, tail, western::decompose(unit))
            }
            CodePage::Japanese => {
                let Ok((unit, next)) = cp932::decode_one(*first, tail, how.invalid) else { return Some(Written::Untranslatable(out)) };
                (unit, next, cp932::decompose(unit))
            }
        };
        let parts = match split {
            Some(parts) if how.composite => parts.to_vec(),
            Some(_) | None => vec![unit],
        };
        match room {
            Some(room) if room < parts.len() => {
                out.extend(parts.iter().take(room));
                if !next.is_empty() {
                    return (page == CodePage::Western).then_some(Written::Short(out));
                }
            }
            Some(_) | None => out.extend(parts),
        }
        rest = next;
    }
    Some(Written::Done(out))
}

/// 既定の文字 (`lpDefaultChar` が NULL なら `?`。932 でも 1252 でも同じ)。実機は最初のバイトだけを使う。
///
/// # 契約
/// - 拒む: 読めない番地と、932 の先頭のバイトで始まる既定の文字は `Unsupported`
/// - 後: `at` が 0 なら CPINFO の既定の文字、それ以外なら `at` の最初のバイト @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&str, &mut Ctx<Kernel32>, CodePage, u32) -> Result<u8, End>)]
fn default_byte(api: &'static str, ctx: &mut Ctx<'_, '_, Kernel32>, page: CodePage, at: u32) -> Result<u8, End> {
    let [byte, _] = CP932_INFO.default_char;
    if at == 0 {
        return Ok(byte);
    }
    let mut byte = [0];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut byte).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory));
    }
    let [byte] = byte;
    if page == CodePage::Japanese && cp932::is_lead(byte) {
        return Err(unsupported(api, Kernel32Case::DefaultCharLeadByte));
    }
    Ok(byte)
}

/// UTF-16 の列を、コードページ `page` で、`capacity` バイト (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
/// 返す真偽は、入れ物へ書いた (大きさを問うなら数えた) 文字に既定の文字があったか (実機は、足りずに
/// 書かなかった文字を数えない)。サロゲートは組でも一つずつ変換する。
///
/// # 契約
/// - 後: 書いた (大きさを問うなら数えた) バイト、足りずに止まったか、書いた文字に既定の文字があったか @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn encode_into(units: &[u16], page: CodePage, best_fit: bool, default: u8, capacity: Option<usize>) -> Filled {
    let mut filled = Filled { bytes: Vec::new(), short: false, used: false };
    for unit in units {
        let encoded = match page {
            CodePage::Western => western::encode(*unit, best_fit),
            CodePage::Japanese => cp932::encode(*unit, best_fit),
        };
        let (first, second) = match encoded {
            Encoded::One(byte) => (byte, None),
            Encoded::Two(lead, trail) => (lead, Some(trail)),
            Encoded::Default => (default, None),
        };
        let len = if second.is_some() { 2 } else { 1 };
        if capacity.is_some_and(|room| filled.bytes.len().saturating_add(len) > room) {
            filled.short = true;
            return filled;
        }
        filled.used |= encoded == Encoded::Default;
        filled.bytes.push(first);
        if let Some(trail) = second {
            filled.bytes.push(trail);
        }
    }
    filled
}

/// `encode_into` の結果。
#[derive(Debug, PartialEq, Eq)]
pub struct Filled {
    /// 書いた (大きさを問うなら数えた) バイト。
    pub bytes: Vec<u8>,
    /// 入れ物が足りずに止まった。
    pub(crate) short: bool,
    /// 既定の文字を使った。
    pub(crate) used: bool,
}

/// `count` を返す値にする。
///
/// # 契約
/// - 拒む: u32 に入らない数は `Unsupported`
/// - 後: `written` を u32 にした値 @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 個数はどの値でも (数えを写すだけ)
fn count(api: &'static str, written: usize) -> Result<u32, End> {
    u32::try_from(written).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MultiByteToWideChar (932・1252・65001) と同じ値・最後のエラーコード・出力先の内容 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書いた後に書けないメモリに出会えば、書いた分を残して止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber, Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn multi_byte_to_wide_char(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (code_page, flags, text, text_len, wide, wide_len): (CodePageNumber, Flags, Va, DataLength, Va, DataLength),
) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    let Some(conversion) = usable(ctx, API, code_page.0, (text, text_len, wide, wide_len))? else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let page = match conversion {
        Conversion::Table(page) => page,
        Conversion::Oem437 => return oem437_to_wide(ctx, (flags, text, text_len, wide, wide_len)),
        Conversion::Utf8 | Conversion::Missing => return utf8_to_wide(ctx, (flags, text, text_len, wide, wide_len)),
    };
    // MB_PRECOMPOSED (0x1) と MB_USEGLYPHCHARS (0x4) は、実機で 932 と 1252 のどの列も変えなかった。
    let how = match flags.0 {
        0 | MB_PRECOMPOSED | MB_USEGLYPHCHARS => Decoding { invalid: Invalid::Replace, composite: false },
        MB_COMPOSITE => Decoding { invalid: Invalid::Replace, composite: true },
        0x8 | 0x9 | 0xC => Decoding { invalid: Invalid::Fail, composite: false },
        0xA => Decoding { invalid: Invalid::Fail, composite: true },
        0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x8000_0000 => return ctx.fail(WinError::INVALID_FLAGS, 0),
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredFlagOnWindows)),
    };
    let (bytes, capacity) = multi_byte_input(ctx, API, (text, text_len, wide_len))?;
    let Some(written) = decode_into(&bytes, page, how, capacity) else {
        return Err(unsupported(API, Kernel32Case::CompositeAcrossBuffer));
    };
    let (units, error) = match written {
        Written::Done(units) => (units, None),
        Written::Untranslatable(units) => (units, Some(WinError::NO_UNICODE_TRANSLATION)),
        Written::Short(units) => (units, Some(WinError::INSUFFICIENT_BUFFER)),
    };
    if capacity.is_some() {
        write_text(ctx, API, (text.get(), bytes.len()), wide.get(), &crate::guest::le_bytes(&units))?;
    }
    match error {
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(count(API, units.len())?)),
    }
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の WideCharToMultiByte (932・1252・65001) と同じ値・最後のエラーコード・出力先と used の内容 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書いた後に used を書けなければ、書いた分を残して止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber, Flags, Va, DataLength, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn wide_char_to_multi_byte(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    (code_page, flags, wide, wide_len, text, text_len, default_char, used_default): (CodePageNumber, Flags, Va, DataLength, Va, DataLength, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    let Some(conversion) = usable(ctx, API, code_page.0, (wide, wide_len, text, text_len))? else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let page = match conversion {
        Conversion::Table(page) => page,
        Conversion::Oem437 => return wide_to_oem437(ctx, (flags, wide, wide_len, text, text_len, default_char, used_default)),
        Conversion::Utf8 | Conversion::Missing => return wide_to_utf8(ctx, (flags, wide, wide_len, text, text_len, used_default)),
    };
    let Some(flags) = flags::read(API, flags.0)? else {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    };
    let (units, capacity) = wide_input(ctx, API, (wide, wide_len, text_len))?;
    let best_fit = flags.best_fit(API, &units)?;
    let default = default_byte(API, ctx, page, default_char.get())?;
    let Filled { bytes, short, used } = encode_into(&units, page, best_fit, default, capacity);
    let error = short.then_some(WinError::INSUFFICIENT_BUFFER);
    if capacity.is_some() {
        write_text(ctx, API, (wide.get(), units.len().saturating_mul(2)), text.get(), &bytes)?;
    }
    if used_default.get() != 0 {
        write_out(ctx, API, used_default.get(), &(if used { TRUE } else { FALSE }).to_le_bytes())?;
    }
    match error {
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(count(API, bytes.len())?)),
    }
}

/// MultiByteToWideChar の 437。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: MB_PRECOMPOSED の他の旗、読めない・書けないメモリは `Unsupported`
/// - 後: バイトごとの文字を書く。入れ物が足りなければ入るだけ書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) 単位の数 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn oem437_to_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, text, text_len, wide, wide_len): (Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    if flags.0 != 0 && flags.0 != MB_PRECOMPOSED {
        return Err(unsupported(API, Kernel32Case::UnmeasuredFlagOnWindows));
    }
    let (bytes, capacity) = multi_byte_input(ctx, API, (text, text_len, wide_len))?;
    let mut units: Vec<u16> = bytes.iter().map(|&byte| oem437_unit(byte)).collect();
    let short = capacity.is_some_and(|room| room < units.len());
    if let Some(room) = capacity {
        units.truncate(room);
        write_text(ctx, API, (text.get(), bytes.len()), wide.get(), &crate::guest::le_bytes(&units))?;
    }
    if short {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count(API, units.len())?))
}

/// WideCharToMultiByte の 437。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: 旗があるか、437 に無い文字 (Windows は近い字にする) があるか、読めない・書けないメモリは `Unsupported`
/// - 後: 文字ごとのバイトを書き、used には FALSE。入れ物が足りなければ入るだけ書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) バイトの数 @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書いた後に used を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn wide_to_oem437(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, wide, wide_len, text, text_len, default_char, used_default): (Flags, Va, DataLength, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    if flags.0 != 0 {
        return Err(unsupported(API, Kernel32Case::UnmeasuredFlagOnWindows));
    }
    let (units, capacity) = wide_input(ctx, API, (wide, wide_len, text_len))?;
    let mut bytes = units.iter().map(|&unit| oem437_byte(unit)).collect::<Option<Vec<u8>>>().ok_or(unsupported(API, Kernel32Case::Oem437NearLetter))?;
    // 全ての文字が 437 にあるので、既定の文字は書かない (読めるかは Windows と同じく確かめる)。
    default_byte(API, ctx, CodePage::Western, default_char.get())?;
    let short = capacity.is_some_and(|room| room < bytes.len());
    if let Some(room) = capacity {
        bytes.truncate(room);
        write_text(ctx, API, (wide.get(), units.len().saturating_mul(2)), text.get(), &bytes)?;
    }
    if used_default.get() != 0 {
        write_out(ctx, API, used_default.get(), &FALSE.to_le_bytes())?;
    }
    if short {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count(API, bytes.len())?))
}

/// MultiByteToWideChar(CP_UTF8)。引数の誤りは呼ぶ側で調べてある。
///
/// # 契約
/// - 拒む: 扱わない使い方 (読めない・書けないメモリ、重なる入れ物) は `Unsupported`
/// - 後: 旗が UTF8_MB_FLAGS の外なら ERROR_INVALID_FLAGS で 0。MB_ERR_INVALID_CHARS で変換できない列があれば何も書かずに ERROR_NO_UNICODE_TRANSLATION で 0。入れ物が足りなければ入るだけの単位を書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) 単位の数 (最後のエラーは変えない) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End>)]
fn utf8_to_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, text, text_len, wide, wide_room): (Flags, Va, DataLength, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    if flags.0 & !UTF8_MB_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    let (bytes, capacity) = multi_byte_input(ctx, API, (text, text_len, wide_room))?;
    let decoded = utf8::decode(&bytes, capacity);
    if decoded.invalid && flags.0 & MB_ERR_INVALID_CHARS != 0 {
        return ctx.fail(WinError::NO_UNICODE_TRANSLATION, 0);
    }
    if capacity.is_some() {
        write_text(ctx, API, (text.get(), bytes.len()), wide.get(), &crate::guest::le_bytes(&decoded.units))?;
    }
    if decoded.short {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count(API, decoded.units.len())?))
}

/// WideCharToMultiByte(CP_UTF8)。引数の誤りは呼ぶ側で調べてある。`lpDefaultChar` は読まない (組にならない代用は
/// いつも U+FFFD になる。guest/utf8conv.golden の wdef.high)。
///
/// # 契約
/// - 拒む: 扱わない使い方 (読めない・書けないメモリ、重なる入れ物) は `Unsupported`
/// - 後: 旗が UTF8_WC_FLAGS の外なら ERROR_INVALID_FLAGS で 0。`used` が NULL でなければ列に組にならない代用があったかを書く。WC_ERR_INVALID_CHARS で組にならない代用があれば ERROR_NO_UNICODE_TRANSLATION で 0。入れ物が足りなければ入るだけの文字を書いて ERROR_INSUFFICIENT_BUFFER で 0。他は書いた (問われた) バイトの数 (最後のエラーは変えない) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先か `used` を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End>)]
fn wide_to_utf8(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, wide, wide_len, text, text_room, used): (Flags, Va, DataLength, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    if flags.0 & !UTF8_WC_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    let (units, capacity) = wide_input(ctx, API, (wide, wide_len, text_room))?;
    let filled = utf8::encode(&units, capacity);
    if used.get() != 0 {
        write_out(ctx, API, used.get(), &(if filled.invalid { TRUE } else { FALSE }).to_le_bytes())?;
    }
    if filled.invalid && flags.0 & WC_ERR_INVALID_CHARS != 0 {
        return ctx.fail(WinError::NO_UNICODE_TRANSLATION, 0);
    }
    if capacity.is_some() {
        write_text(ctx, API, (wide.get(), units.len().saturating_mul(2)), text.get(), &filled.bytes)?;
    }
    if filled.short {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count(API, filled.bytes.len())?))
}

/// 出力の長さの引数 (0 は大きさを問う)。負の長さは呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 拒む: usize に入らない長さは `Unsupported`
/// - 後: 0 なら `None`、他はその数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
fn room(api: &'static str, value: u32) -> Result<Option<usize>, End> {
    if value == 0 {
        return Ok(None);
    }
    usize::try_from(value).map(Some).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))
}

/// MultiByteToWideChar の入力のバイト列と、出力の入れ物の UTF-16 の単位の数 (0 で大きさを問うなら `None`)。
///
/// # 契約
/// - 拒む: `length`・`room` の拒むもの、読めない入力は `Unsupported`
/// - 後: 入力のバイト (-1 なら終わりの 0 を含む) と入れ物の単位の数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (Va, DataLength, DataLength)) -> Result<(Vec<u8>, Option<usize>), End>)]
fn multi_byte_input(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (text, text_len, wide_len): (Va, DataLength, DataLength)) -> Result<(Vec<u8>, Option<usize>), End> {
    let Some(bytes) = read_bytes(ctx.process(), ctx.env(), text.get(), length(api, text_len.0)?)? else { return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory)) };
    Ok((bytes, room(api, wide_len.0)?))
}

/// WideCharToMultiByte の入力の UTF-16 の単位と、出力の入れ物のバイトの数 (0 で大きさを問うなら `None`)。
///
/// # 契約
/// - 拒む: `length`・`room` の拒むもの、読めない入力は `Unsupported`
/// - 後: 入力の単位 (-1 なら終わりの 0 を含む) と入れ物のバイトの数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (Va, DataLength, DataLength)) -> Result<(Vec<u16>, Option<usize>), End>)]
fn wide_input(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (wide, wide_len, text_len): (Va, DataLength, DataLength)) -> Result<(Vec<u16>, Option<usize>), End> {
    let Some(units) = read_units(ctx.process(), ctx.env(), wide.get(), length(api, wide_len.0)?)? else { return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory)) };
    Ok((units, room(api, text_len.0)?))
}

/// 変換した文字を、読んだ入力 `input` (番地とバイトの数) と重ならない入れ物へ書く。
///
/// 重なりは実際に書くバイトで調べる (入れ物の長さを大きく偽って渡すゲストがある。guest/sfxfile.golden の convert)。
///
/// # 契約
/// - 拒む: 書くバイトが入力と重なるか、書けないメモリは `Unsupported`
/// - 後: `at` から `data` を書いた @test(sake::guests sfxfile::the_default_host_matches_windows) @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書けるところまで書いて止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, usize), u32, &[u8]) -> Result<(), End>)]
fn write_text(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (input, input_len): (u32, usize), at: u32, data: &[u8]) -> Result<(), End> {
    overlap(api, input, input_len, at, data.len())?;
    write_out(ctx, api, at, data)
}

/// 変換の出力をゲストのメモリへ書く。
///
/// # 契約
/// - 拒む: 書けないメモリは `Unsupported`
/// - 後: `at` から `data` を書いた @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書けるところまで書いて止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, &[u8]) -> Result<(), End>)]
fn write_out(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, at: u32, data: &[u8]) -> Result<(), End> {
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), data).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(())
}

/// 入力と出力の入れ物が重なれば止める (実機の結果は測っていない)。
///
/// # 契約
/// - 拒む: 二つの範囲が重なれば `Unsupported`
/// - 後: 重ならない @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
fn overlap(api: &'static str, input: u32, input_len: usize, output: u32, output_len: usize) -> Result<(), End> {
    let span = |start: u32, len: usize| (u64::from(start), u64::from(start).saturating_add(u64::clamped(len)));
    let ((a, b), (c, d)) = (span(input, input_len), span(output, output_len));
    if a < d && c < b {
        return Err(unsupported(api, Kernel32Case::OverlappingInOut));
    }
    Ok(())
}

/// ゲストのバイト列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` のバイト (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, Length) -> Result<Option<Vec<u8>>, End>)]
pub fn read_bytes(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u8>>, End> {
    match len {
        Length::Counted(count) => abi::read_vec(process, env, Va::new(at), crate::guest::host_len(count)).or_none(),
        Length::Terminated => Ok(abi::read_c_string(process, env, Va::new(at), usize::MAX).or_none()?.flatten().map(|mut bytes| {
            bytes.push(0);
            bytes
        })),
    }
}

/// ゲストの UTF-16 の列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` の UTF-16 (-1 なら終わりの 0 を含む) @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests ctype::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32, Length) -> Result<Option<Vec<u16>>, End>)]
pub fn read_units(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u16>>, End> {
    let mut units = Vec::new();
    let mut next = Va::new(at);
    loop {
        if let Length::Counted(count) = len
            && units.len() >= crate::guest::host_len(count)
        {
            return Ok(Some(units));
        }
        let Some(unit) = abi::read_value::<[u8; 2]>(process, env, next).or_none()? else { return Ok(None) };
        let unit = u16::from_le_bytes(unit);
        units.push(unit);
        if matches!(len, Length::Terminated) && unit == 0 {
            return Ok(Some(units));
        }
        next = next.wrapping_add(2);
    }
}

/// 測った CPINFO の LeadByte の範囲 (下と上の組の並び。0 と 0 の組で終わる) に `byte` が入るか。
fn in_lead_ranges(ranges: &[u8; 12], byte: u8) -> bool {
    // 閉包で選ぶ繰り返し (`take_while`・`any`) と組の型紙は Flux が扱えないので、`for` で位置を読む。
    for &[low, high] in ranges.as_chunks::<2>().0 {
        if low == 0 && high == 0 {
            return false;
        }
        if low <= byte && byte <= high {
            return true;
        }
    }
    false
}

/// # 契約
/// - 拒む: IsDBCSLeadByteEx の扱わない使い方は `Unsupported`
/// - 後: IsDBCSLeadByteEx(CP_ACP, byte) と同じ値で、最後のエラーを変えない (guest/krkrboot.golden の lead.differ) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — IsDBCSLeadByteEx と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CharByte,)) -> Result<Reply, End>)]
fn is_dbcs_lead_byte(ctx: &mut Ctx<'_, '_, Kernel32>, (byte,): (CharByte,)) -> Result<Reply, End> {
    is_dbcs_lead_byte_ex(ctx, (CodePageNumber(ANSI_PAGES[0]), byte))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の IsDBCSLeadByteEx と同じ値と最後のエラーコード @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests acp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーコードを書いた後の kome の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber, CharByte)) -> Result<Reply, End>)]
fn is_dbcs_lead_byte_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (code_page, byte): (CodePageNumber, CharByte)) -> Result<Reply, End> {
    const API: &str = "IsDBCSLeadByteEx";
    // 引数は BYTE で、上位のバイトは呼ぶ側の残りなので読まない。
    let [byte, ..] = byte.0.to_le_bytes();
    let lead = match page(API, named(ctx, API, code_page.0)?, ctx.core().code_page)? {
        Page::Cp932 => cp932::is_lead(byte),
        // 測った CPINFO の LeadByte の範囲 (0 と 0 の組で終わる)。
        Page::Measured(info) => in_lead_ranges(&info.lead_byte, byte),
        Page::Missing => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    Ok(Reply::Return(if lead { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の GetCPInfo と同じ値・最後のエラーコード・CPINFO @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests acp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — CPINFO を書けなければ止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber, Va)) -> Result<Reply, End>)]
fn get_cp_info(ctx: &mut Ctx<'_, '_, Kernel32>, (code_page, info): (CodePageNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GetCPInfo";
    let found = match page(API, named(ctx, API, code_page.0)?, ctx.core().code_page)? {
        Page::Cp932 => &CP932_INFO,
        Page::Measured(info) => info,
        Page::Missing => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let mut data = Vec::with_capacity(18);
    data.extend(found.max_char_size.to_le_bytes());
    data.extend(found.default_char);
    data.extend(found.lead_byte);
    if abi::write_bytes(ctx.process(), ctx.env(), info, &data).or_fault()?.is_err() {
        return Err(unsupported(API, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(TRUE))
}

/// 既定の ANSI コードページ `code_page` のバイトの列を UTF-16 にする ([`ansi`] の逆)。
///
/// # 契約
/// - 拒む: 932 で変換できない列があれば `None`
/// - 後: 932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ単位、1252 は表の文字 @test(sake::guests process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn wide(bytes: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    widen(bytes, code_page, Invalid::Fail)
}

/// 既定の ANSI コードページ `code_page` のバイトの列を、変換できない列の扱い `invalid` で UTF-16 にする。
///
/// # 契約
/// - 拒む: `invalid` が `Fail` で 932 で変換できない列があれば `None`
/// - 後: 932 は MultiByteToWideChar(932) と同じ単位 (`Replace` なら変換できない組は置き換える)、1252 は表の文字 @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn widen(bytes: &[u8], code_page: CodePage, invalid: Invalid) -> Option<Vec<u16>> {
    match code_page {
        CodePage::Western => Some(bytes.iter().map(|byte| western_unit(*byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, invalid).ok(),
    }
}

/// SHIFTJIS_CHARSET のフォントで描くか測るバイト列を UTF-16 にする (文字が無い列は MultiByteToWideChar の置き換えの文字)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は全ての列に文字を返す)。変換が失敗したと答えれば `None`
/// - 後: 932 の旗の無い MultiByteToWideChar と同じ文字 (文字の無い組は U+30FB) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[must_use]
pub fn drawn_japanese(bytes: &[u8]) -> Option<Vec<u16>> {
    cp932::decode(bytes, Invalid::Replace).ok()
}

/// UTF-16 の文字列を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: 1252 の表に無い、仮名でも漢字 (U+4E00 から U+9FFF) でもない文字があれば `None` (932 は拒まない)
/// - 後: 932 は WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`。日本語版 Windows 実機の guest/loadstr.ja-golden)、1252 は表のそのままの対応で、仮名と漢字は既定の文字 `?` (guest/dxmenuja.golden の text) @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::guests dxmenuja::the_default_host_matches_windows) @test(sake::guests exename::the_default_host_matches_windows) @test(sake::guests loadstr_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    match code_page {
        CodePage::Western => units.iter().map(|unit| western(*unit).or(matches!(unit, 0x3040..=0x30FF | 0x4E00..=0x9FFF).then_some(b'?'))).collect(),
        CodePage::Japanese => Some(cp932_bytes(units)),
    }
}

/// UTF-16 の文字列を 932 のバイトにする。
///
/// # 契約
/// - 後: WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`) @test(sake::guests loadstr_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[must_use]
pub fn cp932_bytes(units: &[u16]) -> Vec<u8> {
    let [default, _] = CP932_INFO.default_char;
    encode_into(units, CodePage::Japanese, true, default, None).bytes
}

/// 932 の ANSI の性質: どの文字も一バイトか二バイトになり (変換できなければ既定の文字 `?`)、ASCII はそのまま。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(every_unit_has_japanese_ansi_bytes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
pub(crate) fn japanese_ansi_holds(unit: u16) {
    let bytes = ansi(&[unit], CodePage::Japanese);
    assert!(bytes.as_ref().is_some_and(|bytes| (1..=2).contains(&bytes.len())));
    if let Ok(ascii) = u8::try_from(unit) && ascii.is_ascii() {
        assert_eq!(bytes, Some(vec![ascii]));
    }
}

#[cfg(test)]
mod tests {
    /// どの UTF-16 の単位も、932 の ANSI で一バイトか二バイトになる (Kani の `every_unit_has_japanese_bytes` と同じ性質)。
    #[test]
    fn every_unit_has_japanese_ansi_bytes() {
        for unit in 0..=u16::MAX {
            super::japanese_ansi_holds(unit);
        }
    }
}

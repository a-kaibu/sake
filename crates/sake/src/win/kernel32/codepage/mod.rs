//! コードページの変換 (kernel32 の `MultiByteToWideChar`・`WideCharToMultiByte`・`IsDBCSLeadByteEx`・
//! `GetCPInfo`)。
//!
//! 変換するのはコードページ 932 だけで、表と関数の約束は Windows 実機の出力 (guest/cp932.golden)
//! から決めた。他のコードページは、実機で有無と `CPINFO` を測ったものだけを `GetCPInfo` が答え、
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
pub(crate) mod utf8;
mod flags;
pub mod valid;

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
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コードページの関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "AreFileApisANSI", are_file_apis_ansi),
    api!(Kernel32, "GetACP", get_acp),
    api!(Kernel32, "IsDBCSLeadByte", is_dbcs_lead_byte),
    api!(Kernel32, "MultiByteToWideChar", multi_byte_to_wide_char),
    api!(Kernel32, "WideCharToMultiByte", wide_char_to_multi_byte),
    api!(Kernel32, "IsDBCSLeadByteEx", is_dbcs_lead_byte_ex),
    api!(Kernel32, "GetCPInfo", get_cp_info),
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
/// 扱わない既定のコードページの名前 (CP_OEMCP・CP_MACCP)。
const OTHER_PAGES: [u32; 2] = [1, 2];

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
pub(crate) struct PageInfo {
    /// MaxCharSize。
    pub(crate) max_char_size: u32,
    /// DefaultChar。
    pub(crate) default_char: [u8; 2],
    /// LeadByte。
    pub(crate) lead_byte: [u8; 12],
}

include!(concat!(env!("OUT_DIR"), "/pages_table.rs"));

/// `code_page` を引く (CP_ACP と CP_THREAD_ACP は `acp`)。CP_OEMCP・CP_MACCP と、測っていない番号は扱わない。
///
/// # 契約
/// - 拒む: CP_OEMCP・CP_MACCP と、実機で測っていない番号は `Unsupported`
/// - 後: 932、測った他のコードページの CPINFO、無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&str, u32, u32) -> Result<Page, End>)]
fn page(api: &'static str, code_page: u32, acp: u32) -> Result<Page, End> {
    let code_page = if ANSI_PAGES.contains(&code_page) { acp } else { code_page };
    if code_page == CP932 {
        return Ok(Page::Cp932);
    }
    if OTHER_PAGES.contains(&code_page) {
        return Err(unsupported(api, Kernel32Case::OemOrMacCodePage));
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
    /// 932。
    Cp932,
    /// 65001 (UTF-8)。
    Utf8,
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
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32, [u32; 4]) -> Result<Option<Conversion>, End>)]
fn usable(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, code_page: u32, [source, source_len, out, out_len]: [u32; 4]) -> Result<Option<Conversion>, End> {
    let room = out_len.cast_signed();
    let invalid_parameter = source == 0 || source_len == 0 || room < 0 || (out == 0 && room > 0);
    let conversion = conversion(api, code_page, ctx.core().code_page.number())?;
    Ok((conversion != Conversion::Missing && !invalid_parameter).then_some(conversion))
}

/// 変換の関数の扱うコードページを引く。
///
/// # 契約
/// - 拒む: `page` の拒むものと、測った 932・65001 以外のコードページは `Unsupported`
/// - 後: 932、65001、実機に無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&str, u32, u32) -> Result<Conversion, End>)]
fn conversion(api: &'static str, code_page: u32, acp: u32) -> Result<Conversion, End> {
    match page(api, code_page, acp)? {
        Page::Cp932 => Ok(Conversion::Cp932),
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
#[derive(Clone, Copy)]
pub(in crate::win) enum Length {
    Terminated,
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
#[flux_rs::spec(fn(&str, u32) -> Result<Length, End>)]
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

/// 932 の列を、`capacity` 個 (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
///
/// 実機の順: 入れ物が埋まっていて列が残っていれば、次の文字を読む前に足りない (その文字が変換
/// できなくても)。MB_COMPOSITE で二つに分けた文字が入れ物の境目にかかると、入る方だけを書き、
/// それが列の最後の文字なら成功する。最後でないときは実機の結果を測っていないので `None`。
///
/// # 契約
/// - 拒む: MB_COMPOSITE で分けた文字が、列の途中で入れ物の境目にかかるなら `None`
/// - 後: 実機と同じ順 (入れ物が埋まって列が残れば次の文字を読む前に足りない、変換できない列で止まる) で書いた文字と止まった理由 @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Decoding, Option<usize>) -> Option<Written>)]
pub(crate) fn decode_into(bytes: &[u8], how: Decoding, capacity: Option<usize>) -> Option<Written> {
    let mut out = Vec::new();
    let mut rest = bytes;
    // 残りの切れ端の型紙 (`[first, tail @ ..]`) は Flux が扱えないので、`split_first` で分ける。
    while let Some((first, tail)) = rest.split_first() {
        let room = capacity.map(|room| room.saturating_sub(out.len()));
        if room == Some(0) {
            return Some(Written::Short(out));
        }
        let Ok((unit, next)) = cp932::decode_one(*first, tail, how.invalid) else { return Some(Written::Untranslatable(out)) };
        let parts = match cp932::decompose(unit) {
            Some(parts) if how.composite => parts.to_vec(),
            Some(_) | None => vec![unit],
        };
        match room {
            Some(room) if room < parts.len() => {
                if !next.is_empty() {
                    return None;
                }
                out.extend(parts.iter().take(room));
            }
            Some(_) | None => out.extend(parts),
        }
        rest = next;
    }
    Some(Written::Done(out))
}

/// 既定の文字 (`lpDefaultChar` が NULL なら 932 の既定の文字)。実機は最初のバイトだけを使う。
///
/// # 契約
/// - 拒む: 読めない番地と、先頭のバイトで始まる既定の文字は `Unsupported`
/// - 後: `at` が 0 なら CPINFO の既定の文字、それ以外なら `at` の最初のバイト @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&str, &mut Ctx<Kernel32>, u32) -> Result<u8, End>)]
fn default_byte(api: &'static str, ctx: &mut Ctx<'_, '_, Kernel32>, at: u32) -> Result<u8, End> {
    let [byte, _] = CP932_INFO.default_char;
    if at == 0 {
        return Ok(byte);
    }
    let mut byte = [0];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut byte).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory));
    }
    let [byte] = byte;
    if cp932::is_lead(byte) {
        return Err(unsupported(api, Kernel32Case::DefaultCharLeadByte));
    }
    Ok(byte)
}

/// UTF-16 の列を、`capacity` バイト (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
/// 返す真偽は、入れ物へ書いた (大きさを問うなら数えた) 文字に既定の文字があったか (実機は、足りずに
/// 書かなかった文字を数えない)。サロゲートは組でも一つずつ変換する。
///
/// # 契約
/// - 後: 書いた (大きさを問うなら数えた) バイト、足りずに止まったか、書いた文字に既定の文字があったか @test(sake::guests cp932::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16], bool, u8, Option<usize>) -> Filled)]
pub(crate) fn encode_into(units: &[u16], best_fit: bool, default: u8, capacity: Option<usize>) -> Filled {
    let mut filled = Filled { bytes: Vec::new(), short: false, used: false };
    for unit in units {
        let encoded = cp932::encode(*unit, best_fit);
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
pub(crate) struct Filled {
    /// 書いた (大きさを問うなら数えた) バイト。
    pub(crate) bytes: Vec<u8>,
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
#[flux_rs::spec(fn(&str, usize) -> Result<u32, End>)]
fn count(api: &'static str, written: usize) -> Result<u32, End> {
    u32::try_from(written).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MultiByteToWideChar(932) と同じ値・最後のエラーコード・出力先の内容 @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書いた後に書けないメモリに出会えば、書いた分を残して止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 6]) -> Result<Reply, End>)]
fn multi_byte_to_wide_char(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    [code_page, flags, text, text_len, wide, wide_len]: [u32; 6],
) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    let Some(conversion) = usable(ctx, API, code_page, [text, text_len, wide, wide_len])? else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    if conversion == Conversion::Utf8 {
        return utf8_to_wide(ctx, [flags, text, text_len, wide, wide_len]);
    }
    // MB_PRECOMPOSED (0x1) と MB_USEGLYPHCHARS (0x4) は、実機で 932 のどの 1・2 バイトの列も変えなかった。
    let how = match flags {
        0 | MB_PRECOMPOSED | MB_USEGLYPHCHARS => Decoding { invalid: Invalid::Replace, composite: false },
        MB_COMPOSITE => Decoding { invalid: Invalid::Replace, composite: true },
        0x8 | 0x9 | 0xC => Decoding { invalid: Invalid::Fail, composite: false },
        0xA => Decoding { invalid: Invalid::Fail, composite: true },
        0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x8000_0000 => return ctx.fail(WinError::INVALID_FLAGS, 0),
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredFlagOnWindows)),
    };
    let (bytes, capacity) = multi_byte_input(ctx, API, [text, text_len, wide, wide_len])?;
    let Some(written) = decode_into(&bytes, how, capacity) else {
        return Err(unsupported(API, Kernel32Case::CompositeAcrossBuffer));
    };
    let (units, error) = match written {
        Written::Done(units) => (units, None),
        Written::Untranslatable(units) => (units, Some(WinError::NO_UNICODE_TRANSLATION)),
        Written::Short(units) => (units, Some(WinError::INSUFFICIENT_BUFFER)),
    };
    if capacity.is_some() {
        write_out(ctx, API, wide, &crate::guest::le_bytes(&units))?;
    }
    match error {
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(count(API, units.len())?)),
    }
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の WideCharToMultiByte(932) と同じ値・最後のエラーコード・出力先と used の内容 @test(sake::guests cp932::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書いた後に used を書けなければ、書いた分を残して止める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 8]) -> Result<Reply, End>)]
fn wide_char_to_multi_byte(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    [code_page, flags, wide, wide_len, text, text_len, default_char, used_default]: [u32; 8],
) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    let Some(conversion) = usable(ctx, API, code_page, [wide, wide_len, text, text_len])? else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    if conversion == Conversion::Utf8 {
        return wide_to_utf8(ctx, [flags, wide, wide_len, text, text_len, used_default]);
    }
    let Some(flags) = flags::read(API, flags)? else {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    };
    let (units, capacity) = wide_input(ctx, API, [wide, wide_len, text, text_len])?;
    let best_fit = flags.best_fit(API, &units)?;
    let default = default_byte(API, ctx, default_char)?;
    let Filled { bytes, short, used } = encode_into(&units, best_fit, default, capacity);
    let error = short.then_some(WinError::INSUFFICIENT_BUFFER);
    if capacity.is_some() {
        write_out(ctx, API, text, &bytes)?;
    }
    if used_default != 0 {
        write_out(ctx, API, used_default, &(if used { TRUE } else { FALSE }).to_le_bytes())?;
    }
    match error {
        Some(error) => ctx.fail(error, 0),
        None => Ok(Reply::Return(count(API, bytes.len())?)),
    }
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 5]) -> Result<Reply, End>)]
fn utf8_to_wide(ctx: &mut Ctx<'_, '_, Kernel32>, [flags, text, text_len, wide, wide_room]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    if flags & !UTF8_MB_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    let (bytes, capacity) = multi_byte_input(ctx, API, [text, text_len, wide, wide_room])?;
    let decoded = utf8::decode(&bytes, capacity);
    if decoded.invalid && flags & MB_ERR_INVALID_CHARS != 0 {
        return ctx.fail(WinError::NO_UNICODE_TRANSLATION, 0);
    }
    if capacity.is_some() {
        write_out(ctx, API, wide, &crate::guest::le_bytes(&decoded.units))?;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 6]) -> Result<Reply, End>)]
fn wide_to_utf8(ctx: &mut Ctx<'_, '_, Kernel32>, [flags, wide, wide_len, text, text_room, used]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    if flags & !UTF8_WC_FLAGS != 0 {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    }
    let (units, capacity) = wide_input(ctx, API, [wide, wide_len, text, text_room])?;
    let filled = utf8::encode(&units, capacity);
    if used != 0 {
        write_out(ctx, API, used, &(if filled.invalid { TRUE } else { FALSE }).to_le_bytes())?;
    }
    if filled.invalid && flags & WC_ERR_INVALID_CHARS != 0 {
        return ctx.fail(WinError::NO_UNICODE_TRANSLATION, 0);
    }
    if capacity.is_some() {
        write_out(ctx, API, text, &filled.bytes)?;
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
#[flux_rs::spec(fn(&str, u32) -> Result<Option<usize>, End>)]
fn room(api: &'static str, value: u32) -> Result<Option<usize>, End> {
    if value == 0 {
        return Ok(None);
    }
    usize::try_from(value).map(Some).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))
}

/// MultiByteToWideChar の入力のバイト列と、出力の入れ物の UTF-16 の単位の数 (0 で大きさを問うなら `None`)。
///
/// # 契約
/// - 拒む: `length`・`room` の拒むもの、読めない入力、入力と入れ物が重なれば `Unsupported`
/// - 後: 入力のバイト (-1 なら終わりの 0 を含む) と入れ物の単位の数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 4]) -> Result<(Vec<u8>, Option<usize>), End>)]
fn multi_byte_input(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [text, text_len, wide, wide_len]: [u32; 4]) -> Result<(Vec<u8>, Option<usize>), End> {
    let Some(bytes) = read_bytes(ctx.process(), ctx.env(), text, length(api, text_len)?)? else { return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory)) };
    let capacity = room(api, wide_len)?;
    if let Some(room) = capacity {
        overlap(api, text, bytes.len(), wide, room.saturating_mul(2))?;
    }
    Ok((bytes, capacity))
}

/// WideCharToMultiByte の入力の UTF-16 の単位と、出力の入れ物のバイトの数 (0 で大きさを問うなら `None`)。
///
/// # 契約
/// - 拒む: `length`・`room` の拒むもの、読めない入力、入力と入れ物が重なれば `Unsupported`
/// - 後: 入力の単位 (-1 なら終わりの 0 を含む) と入れ物のバイトの数 @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 4]) -> Result<(Vec<u16>, Option<usize>), End>)]
fn wide_input(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [wide, wide_len, text, text_len]: [u32; 4]) -> Result<(Vec<u16>, Option<usize>), End> {
    let Some(units) = read_units(ctx.process(), ctx.env(), wide, length(api, wide_len)?)? else { return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory)) };
    let capacity = room(api, text_len)?;
    if let Some(room) = capacity {
        overlap(api, wide, units.len().saturating_mul(2), text, room)?;
    }
    Ok((units, capacity))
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
#[flux_rs::spec(fn(&str, u32, usize, u32, usize) -> Result<(), End>)]
fn overlap(api: &'static str, input: u32, input_len: usize, output: u32, output_len: usize) -> Result<(), End> {
    let span = |start: u32, len: usize| (u64::from(start), u64::from(start).saturating_add(u64::try_from(len).unwrap_or(u64::MAX)));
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
pub(in crate::win) fn read_bytes(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u8>>, End> {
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
pub(in crate::win) fn read_units(process: ProcessId, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u16>>, End> {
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
///
/// # 契約
/// - 後: 0 と 0 の組より前の、どれかの組の下から上までに `byte` が入れば真
///
/// 篩型で絞らない: バイトはどの値でも (範囲の表を引くだけ)
#[flux_rs::spec(fn(&[u8; 12], u8) -> bool)]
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn is_dbcs_lead_byte(ctx: &mut Ctx<'_, '_, Kernel32>, (byte,): (u32,)) -> Result<Reply, End> {
    is_dbcs_lead_byte_ex(ctx, (ANSI_PAGES[0], byte))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の IsDBCSLeadByteEx と同じ値と最後のエラーコード @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests acp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーコードを書いた後の kome の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn is_dbcs_lead_byte_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (code_page, byte): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IsDBCSLeadByteEx";
    // 引数は BYTE で、上位のバイトは呼ぶ側の残りなので読まない。
    let [byte, ..] = byte.to_le_bytes();
    let lead = match page(API, code_page, ctx.core().code_page.number())? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_cp_info(ctx: &mut Ctx<'_, '_, Kernel32>, (code_page, info): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetCPInfo";
    let found = match page(API, code_page, ctx.core().code_page.number())? {
        Page::Cp932 => &CP932_INFO,
        Page::Measured(info) => info,
        Page::Missing => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let mut data = Vec::with_capacity(18);
    data.extend(found.max_char_size.to_le_bytes());
    data.extend(found.default_char);
    data.extend(found.lead_byte);
    if abi::write_bytes(ctx.process(), ctx.env(), Va::new(info), &data).or_fault()?.is_err() {
        return Err(unsupported(API, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(TRUE))
}

/// 1252 の 0x80 から 0x9F のバイトと、その文字 (Windows の表の、文字のある 27 個)。
const WESTERN_HIGH: [(u16, u8); 27] = [
    (0x20AC, 0x80), (0x201A, 0x82), (0x0192, 0x83), (0x201E, 0x84), (0x2026, 0x85), (0x2020, 0x86), (0x2021, 0x87),
    (0x02C6, 0x88), (0x2030, 0x89), (0x0160, 0x8A), (0x2039, 0x8B), (0x0152, 0x8C), (0x017D, 0x8E), (0x2018, 0x91),
    (0x2019, 0x92), (0x201C, 0x93), (0x201D, 0x94), (0x2022, 0x95), (0x2013, 0x96), (0x2014, 0x97), (0x02DC, 0x98),
    (0x2122, 0x99), (0x0161, 0x9A), (0x203A, 0x9B), (0x0153, 0x9C), (0x017E, 0x9E), (0x0178, 0x9F),
];

/// UTF-16 の一文字の、1252 のバイト (表のそのままの対応だけ。最も近い文字への置き換えはしない)。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字 (U+0080 から U+009F の制御文字、表の外の文字) は `None`
/// - 後: ASCII と U+00A0 から U+00FF はそのままの値、表の 27 文字は 0x80 から 0x9F のバイト @test(sake::guests loadstr::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
pub(crate) fn western(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0xA0..=0xFF => u8::try_from(unit).ok(),
        _ => WESTERN_HIGH.iter().find(|(wide, _)| *wide == unit).map(|(_, byte)| *byte),
    }
}

include!(concat!(env!("OUT_DIR"), "/bestfit_table.rs"));

/// UTF-16 の一文字の、似た文字への置き換えもする 1252 のバイト (WideCharToMultiByte の既定の変換)。
///
/// # 契約
/// - 拒む: U+0080 から U+009F の制御文字 (1252 に文字の無い 5 個のバイトと同じ値のものは除く) と、組になって一文字を表すサロゲート (Windows で測っていない) は `None`
/// - 後: 表の文字は [`western`]、1252 に文字の無い 5 個のバイトと同じ値の制御文字はそのバイト (guest/eradate.golden)、似た文字のあるものはそのバイト (guest/bestfit.golden)、他は `?` @test(western_fit_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
pub(crate) fn western_fit(unit: u16) -> Option<u8> {
    match unit {
        0..=0xFF | 0xD800..=0xDFFF => western(unit).or_else(|| u8::try_from(unit).ok().filter(|byte| matches!(byte, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D))),
        _ => Some(WESTERN_BEST_FIT.binary_search_by_key(&unit, |(wide, _)| *wide).ok().and_then(|at| WESTERN_BEST_FIT.get(at)).map_or(b'?', |(_, byte)| *byte)),
    }
}

/// 1252 のバイトの、UTF-16 の一文字 (表の 27 個の他は同じ値。表に文字の無い 0x81・0x8D・0x8F・0x90・0x9D も同じ値)。
///
/// # 契約
/// - 後: 表の 27 個は表の文字、他はバイトと同じ値 @test(sake::guests charlower::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u8) -> u16)]
pub(crate) fn western_unit(byte: u8) -> u16 {
    // 閉包で選ぶ繰り返し (`find`) の後の組の型紙は Flux が扱いにくいので、`for` で読む。
    for &(unit, high) in &WESTERN_HIGH {
        if high == byte {
            return unit;
        }
    }
    u16::from(byte)
}

/// 既定の ANSI コードページ `code_page` のバイトの列を UTF-16 にする ([`ansi`] の逆)。
///
/// # 契約
/// - 拒む: 932 で変換できない列があれば `None`
/// - 後: 932 は MultiByteToWideChar(932, MB_ERR_INVALID_CHARS) と同じ単位、1252 は表の文字 @test(sake::guests process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Option<Vec<u16>>)]
pub(crate) fn wide(bytes: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    match code_page {
        CodePage::Western => Some(bytes.iter().map(|byte| western_unit(*byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, Invalid::Fail).ok(),
    }
}

/// SHIFTJIS_CHARSET のフォントで描くか測るバイト列を UTF-16 にする (文字が無い列は MultiByteToWideChar の置き換えの文字)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は全ての列に文字を返す)。変換が失敗したと答えれば `None`
/// - 後: 932 の旗の無い MultiByteToWideChar と同じ文字 (文字の無い組は U+30FB) @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<u16>>)]
pub(crate) fn drawn_japanese(bytes: &[u8]) -> Option<Vec<u16>> {
    cp932::decode(bytes, Invalid::Replace).ok()
}

/// UTF-16 の文字列を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字があれば `None` (932 は拒まない)
/// - 後: 932 は WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`。日本語版 Windows 実機の guest/loadstr.ja-golden)、1252 は表のそのままの対応 @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::guests exename::the_default_host_matches_windows) @test(sake::guests loadstr_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16], CodePage) -> Option<Vec<u8>>)]
pub(crate) fn ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    match code_page {
        CodePage::Western => units.iter().map(|unit| western(*unit)).collect(),
        CodePage::Japanese => Some(cp932_bytes(units)),
    }
}

/// UTF-16 の文字列を 932 のバイトにする。
///
/// # 契約
/// - 後: WideCharToMultiByte(932, 0) と同じバイト (最も近い文字にもできなければ既定の文字 `?`) @test(sake::guests loadstr_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16]) -> Vec<u8>)]
pub(in crate::win::kernel32) fn cp932_bytes(units: &[u16]) -> Vec<u8> {
    let [default, _] = CP932_INFO.default_char;
    encode_into(units, true, default, None).bytes
}

/// 932 の ANSI の性質: どの文字も一バイトか二バイトになり (変換できなければ既定の文字 `?`)、ASCII はそのまま。
///
/// # 契約
/// - 後: 性質が成り立たなければ panic する @test(every_unit_has_japanese_ansi_bytes)
///
/// 篩型で絞らない: 単位はどの値でも (表を引いて比べるだけ)
#[cfg(any(test, kani))]
#[flux_rs::spec(fn(u16))]
pub(crate) fn japanese_ansi_holds(unit: u16) {
    let bytes = ansi(&[unit], CodePage::Japanese);
    assert!(bytes.as_ref().is_some_and(|bytes| (1..=2).contains(&bytes.len())));
    if let Ok(ascii) = u8::try_from(unit) && ascii.is_ascii() {
        assert_eq!(bytes, Some(vec![ascii]));
    }
}

/// `AreFileApisANSI()`: ファイルの関数の A 版が ANSI コードページで名前を読むか。sake は SetFileApisToOEM を持たないので
/// いつも ANSI。
///
/// # 契約
/// - 拒む: なし
/// - 後: TRUE。最後のエラーは変えない (guest/sysmisc.golden の fileapis.ansi) @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn are_file_apis_ansi(_ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    /// どの UTF-16 の単位も、932 の ANSI で一バイトか二バイトになる (Kani の `user_load_string_japanese_bytes` と同じ性質)。
    #[test]
    fn every_unit_has_japanese_ansi_bytes() {
        for unit in 0..=u16::MAX {
            super::japanese_ansi_holds(unit);
        }
    }

    /// 1252 の似た文字: 表の文字はそのまま、表に無い文字は測った文字か `?`、測っていない単位は拒む。
    #[test]
    fn western_fit_matches_windows() {
        for (unit, byte) in [(0x41, Some(b'A')), (0xE9, Some(0xE9)), (0x20AC, Some(0x80)), (0x0100, Some(b'A')), (0xFF41, Some(b'a')), (0x3042, Some(b'?')), (0x80, None), (0x81, Some(0x81)), (0x9D, Some(0x9D)), (0xD800, None), (0xDFFF, None)] {
            assert_eq!(super::western_fit(unit), byte, "{unit:#06x}");
        }
        for (unit, byte) in super::WESTERN_HIGH {
            assert_eq!(super::western_fit(unit), Some(byte));
        }
    }
}

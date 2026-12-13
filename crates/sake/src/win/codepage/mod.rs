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

pub mod cp932;
mod flags;
pub mod bytemap;
pub mod compare;

use super::api::{Api, At, FALSE, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use cp932::{Encoded, Invalid};

/// コードページの関数。
pub static APIS: [Api; 6] = [
    api!("kernel32", "GetACP", get_acp, 0),
    api!("kernel32", "IsDBCSLeadByte", is_dbcs_lead_byte, 1),
    api!("kernel32", "MultiByteToWideChar", multi_byte_to_wide_char, 6),
    api!("kernel32", "WideCharToMultiByte", wide_char_to_multi_byte, 8),
    api!("kernel32", "IsDBCSLeadByteEx", is_dbcs_lead_byte_ex, 2),
    api!("kernel32", "GetCPInfo", get_cp_info, 2),
];

/// 変換するコードページ。
const CP932: u32 = 932;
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
/// - 前: なし
/// - 拒む: なし
/// - 後: 932、測った他のコードページの CPINFO、無いと測った番号のどれか @test(sake::cp932 cp932::the_default_host_matches_windows)
fn page(api: &'static str, code_page: u32, acp: u32) -> Result<Page, End> {
    let code_page = if ANSI_PAGES.contains(&code_page) { acp } else { code_page };
    if code_page == CP932 {
        return Ok(Page::Cp932);
    }
    // 実機は CP_OEMCP・CP_MACCP を受け付ける (membad プローブの mbt.oemcp/maccp) —
    // 日本語の Windows では OEM のページは 932 と同じなので、写像は 932 を使う。
    if OTHER_PAGES.contains(&code_page) {
        return Ok(Page::Cp932);
    }
    match PAGES.iter().find(|(number, _)| *number == code_page) {
        Some((_, Some(info))) => Ok(Page::Measured(info)),
        Some((_, None)) => Ok(Page::Missing),
        // 実機は知らないページを graceful に失敗させる (membad プローブの mbt.cp1000 は 0)。
        None => Ok(Page::Missing),
    }
}

/// 変換の関数が、932 以外のコードページを ERROR_INVALID_PARAMETER にするか止めるか。
///
/// # 契約
/// - 前: なし
/// - 拒む: `page` の拒むものと、測った 932 以外のコードページは `Unsupported`
/// - 後: 932 なら真、実機に無いと測った番号なら偽 @test(sake::cp932 cp932::the_default_host_matches_windows)
fn convertible(api: &'static str, code_page: u32, acp: u32) -> Result<bool, End> {
    match page(api, code_page, acp)? {
        Page::Cp932 => Ok(true),
        Page::Missing => Ok(false),
        Page::Measured(_) => Err(unsupported(api, "932 以外のコードページの変換")),
    }
}

/// 既定の ANSI コードページ。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 実行の設定の既定の ANSI コードページ (932 か 1252) @test(sake::acp acp::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_acp(win: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.code_page.number()))
}

/// 入力の長さ (`-1` は終わりの 0 まで、終わりの 0 を含む)。
#[derive(Clone, Copy)]
pub(super) enum Length {
    Terminated,
    Counted(u32),
}

/// 入力の長さの引数。0 は呼ぶ側で誤りにしてある。
///
/// # 契約
/// - 前: `value` は 0 でない @caller
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、正の数はその数 @test(sake::cp932 cp932::the_default_host_matches_windows)
fn length(api: &'static str, value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count > 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported(api, "-1 より小さい入力の長さ")),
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
/// - 前: なし
/// - 拒む: MB_COMPOSITE で分けた文字が、列の途中で入れ物の境目にかかるなら `None`
/// - 後: 実機と同じ順 (入れ物が埋まって列が残れば次の文字を読む前に足りない、変換できない列で止まる) で書いた文字と止まった理由 @test(sake::cp932 cp932::the_default_host_matches_windows)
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
/// - 前: なし
/// - 拒む: 先頭のバイトで始まる既定の文字は `Unsupported`
/// - 後: `addr` が 0 なら CPINFO の既定の文字、それ以外なら `addr` の最初のバイト。読めなければ access violation の答え @test(sake::cp932 cp932::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
fn default_byte(api: &'static str, win: &Windows, env: &mut Env<'_>, at: At, addr: u32) -> Result<Result<u8, Reply>, End> {
    let [byte, _] = CP932_INFO.default_char;
    if addr == 0 {
        return Ok(Ok(byte));
    }
    // 実機は読めない既定の文字の指し先を access violation とする (membad プローブの wcmb.defc_wild)。
    let [byte] = match crate::win::api::read_bytes::<1>(win, env, at, addr)? {
        Ok(byte) => byte,
        Err(reply) => return Ok(Err(reply)),
    };
    if cp932::is_lead(byte) {
        return Err(unsupported(api, "先頭のバイトで始まる既定の文字"));
    }
    Ok(Ok(byte))
}

/// UTF-16 の列を、`capacity` バイト (`None` なら大きさを問う) の入れ物へ一文字ずつ変換する。
/// 返す真偽は、入れ物へ書いた (大きさを問うなら数えた) 文字に既定の文字があったか (実機は、足りずに
/// 書かなかった文字を数えない)。サロゲートは組でも一つずつ変換する。
///
/// # 契約
/// - 前: なし
/// - 後: 書いた (大きさを問うなら数えた) バイト、足りずに止まったか、書いた文字に既定の文字があったか @test(sake::cp932 cp932::the_default_host_matches_windows)
pub(crate) fn encode_into(units: &[u16], best_fit: bool, default: u8, capacity: Option<usize>) -> Filled {
    let mut filled = Filled { bytes: Vec::new(), short: false, used: false };
    for unit in units {
        let encoded = cp932::encode(*unit, best_fit);
        let (bytes, len) = match encoded {
            Encoded::One(byte) => ([byte, 0], 1),
            Encoded::Two(lead, trail) => ([lead, trail], 2),
            Encoded::Default => ([default, 0], 1),
        };
        if capacity.is_some_and(|room| filled.bytes.len().saturating_add(len) > room) {
            filled.short = true;
            return filled;
        }
        filled.used |= encoded == Encoded::Default;
        filled.bytes.extend(bytes.iter().take(len));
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
/// - 前: なし
/// - 拒む: u32 に入らない数は `Unsupported`
/// - 後: `written` を u32 にした値 @test(sake::cp932 cp932::the_default_host_matches_windows)
fn count(api: &'static str, written: usize) -> Result<u32, End> {
    u32::try_from(written).map_err(|_| unsupported(api, "4 GiB を超える変換"))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の MultiByteToWideChar(932) と同じ値・最後のエラーコード・出力先の内容 @test(sake::cp932 cp932::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 出力先へ書いた後に書けないメモリに出会えば、書いた分を残して止める
fn multi_byte_to_wide_char(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    [code_page, flags, text, text_len, wide, wide_len]: [u32; 6],
) -> Result<Reply, End> {
    const API: &str = "MultiByteToWideChar";
    let wide_room = wide_len.cast_signed();
    let invalid_parameter = text == 0 || text_len == 0 || wide_room < 0 || (wide == 0 && wide_room > 0);
    if !convertible(API, code_page, win.code_page.number())? || invalid_parameter {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // MB_PRECOMPOSED (0x1) と MB_USEGLYPHCHARS (0x4) は、実機で 932 のどの 1・2 バイトの列も変えなかった。
    let how = match flags {
        0 | MB_PRECOMPOSED | MB_USEGLYPHCHARS => Decoding { invalid: Invalid::Replace, composite: false },
        MB_COMPOSITE => Decoding { invalid: Invalid::Replace, composite: true },
        0x8 | 0x9 | 0xC => Decoding { invalid: Invalid::Fail, composite: false },
        0xA => Decoding { invalid: Invalid::Fail, composite: true },
        0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x8000_0000 => return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0),
        _ => return Err(unsupported(API, "実機で測っていないフラグ")),
    };
    // 実機は野性の入力を検証せず access violation (membad プローブの mb2wc.in_one)。
    let bytes = match read_bytes_raising(win, env, at, text, length(API, text_len)?)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let capacity = if wide_room == 0 { None } else { Some(usize::try_from(wide_room).map_err(|_| unsupported(API, "4 GiB を超える変換"))?) };
    if let Some(room) = capacity {
        overlap(API, text, bytes.len(), wide, room.saturating_mul(2))?;
    }
    let Some(written) = decode_into(&bytes, how, capacity) else {
        return Err(unsupported(API, "MB_COMPOSITE で分けた文字が、列の途中で入れ物の境目にかかる"));
    };
    let (units, error) = match written {
        Written::Done(units) => (units, None),
        Written::Untranslatable(units) => (units, Some(WinError::NO_UNICODE_TRANSLATION)),
        Written::Short(units) => (units, Some(WinError::INSUFFICIENT_BUFFER)),
    };
    if capacity.is_some() {
        let data: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        // 実機は書けない出力を検証せず access violation (membad プローブの mb2wc.out_ro)。
        if let Err(reply) = crate::win::api::write_guest(win, env, at, wide, &data)? {
            return Ok(reply);
        }
    }
    match error {
        Some(error) => win.fail(env, at.thread, error, 0),
        None => Ok(Reply::Return(count(API, units.len())?)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の WideCharToMultiByte(932) と同じ値・最後のエラーコード・出力先と used の内容 @test(sake::cp932 cp932::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 出力先へ書いた後に used を書けなければ、書いた分を残して止める
fn wide_char_to_multi_byte(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    [code_page, flags, wide, wide_len, text, text_len, default_char, used_default]: [u32; 8],
) -> Result<Reply, End> {
    const API: &str = "WideCharToMultiByte";
    let text_room = text_len.cast_signed();
    let invalid_parameter = wide == 0 || wide_len == 0 || text_room < 0 || (text == 0 && text_room > 0);
    if !convertible(API, code_page, win.code_page.number())? || invalid_parameter {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let Some(flags) = flags::read(API, flags)? else {
        return win.fail(env, at.thread, WinError::INVALID_FLAGS, 0);
    };
    let units = match read_units_raising(win, env, at, wide, length(API, wide_len)?)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let best_fit = flags.best_fit(API, &units)?;
    let default = match default_byte(API, win, env, at, default_char)? {
        Ok(byte) => byte,
        Err(reply) => return Ok(reply),
    };
    let capacity = if text_room == 0 { None } else { Some(usize::try_from(text_room).map_err(|_| unsupported(API, "4 GiB を超える変換"))?) };
    if let Some(room) = capacity {
        overlap(API, wide, units.len().saturating_mul(2), text, room)?;
    }
    let Filled { bytes, short, used } = encode_into(&units, best_fit, default, capacity);
    let error = short.then_some(WinError::INSUFFICIENT_BUFFER);
    if capacity.is_some() {
        if let Err(reply) = crate::win::api::write_guest(win, env, at, text, &bytes)? {
            return Ok(reply);
        }
    }
    if used_default != 0 {
        let flag = if used { TRUE } else { FALSE };
        if let Err(reply) = crate::win::api::write_guest(win, env, at, used_default, &flag.to_le_bytes())? {
            return Ok(reply);
        }
    }
    match error {
        Some(error) => win.fail(env, at.thread, error, 0),
        None => Ok(Reply::Return(count(API, bytes.len())?)),
    }
}

/// 入力と出力の入れ物が重なれば止める (実機の結果は測っていない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 二つの範囲が重なれば `Unsupported`
/// - 後: 重ならない @test(sake::cp932 cp932::the_default_host_matches_windows)
fn overlap(api: &'static str, input: u32, input_len: usize, output: u32, output_len: usize) -> Result<(), End> {
    let span = |start: u32, len: usize| (u64::from(start), u64::from(start).saturating_add(u64::try_from(len).unwrap_or(u64::MAX)));
    let ((a, b), (c, d)) = (span(input, input_len), span(output, output_len));
    if a < d && c < b {
        return Err(unsupported(api, "入力と出力の入れ物が重なる"));
    }
    Ok(())
}

/// ゲストのバイト列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// ゲストのバイト列を読む。読めなければ、呼び出し元のスレッドのアクセス違反の例外 (`Err` の返事) —
/// 実機は野性の入力を検証しない (membad プローブの mb2wc.in_one)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `len` のバイト (-1 なら終わりの 0 を含む)。読めなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_bytes_raising(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, len: Length) -> Result<Result<Vec<u8>, Reply>, End> {
    match len {
        Length::Counted(count) => crate::win::api::read_vec(win, env, at, addr, crate::guest::host_len(count)),
        Length::Terminated => crate::win::api::read_cstring(win, env, at, addr),
    }
}

/// ゲストの UTF-16 の列を読む。読めなければ、呼び出し元のスレッドのアクセス違反の例外 (`Err` の返事)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `len` の UTF-16 (-1 なら終わりの 0 を含む)。読めなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_units_raising(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, len: Length) -> Result<Result<Vec<u16>, Reply>, End> {
    let bytes = match len {
        Length::Counted(count) => match crate::win::api::read_vec(win, env, at, addr, crate::guest::host_len(count).saturating_mul(2))? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        },
        Length::Terminated => {
            // 単位ごとに読み進める — 終わりの 0 まで
            let mut units = Vec::new();
            let mut next = addr;
            loop {
                let [lo, hi] = match crate::win::api::read_bytes::<2>(win, env, at, next)? {
                    Ok(bytes) => bytes,
                    Err(reply) => return Ok(Err(reply)),
                };
                let unit = u16::from_le_bytes([lo, hi]);
                units.push(unit);
                if unit == 0 {
                    break;
                }
                next = next.wrapping_add(2);
            }
            return Ok(Ok(units));
        }
    };
    Ok(Ok(bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect()))
}

/// 単位の列をゲストへ書く。書けなければ access violation の答え。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `Ok(())`、書けなければ access violation の答え
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_units_raising(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, units: &[u16]) -> Result<Result<(), Reply>, End> {
    let packed: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    match crate::win::api::write_guest(win, env, at, addr, &packed)? {
        Ok(()) => Ok(Ok(())),
        Err(reply) => Ok(Err(reply)),
    }
}

/// ゲストのバイト列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` のバイト (-1 なら終わりの 0 を含む) @test(sake::cp932 cp932::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_bytes(win: &Windows, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u8>>, End> {
    env.mem(win.process, |mem| match len {
        Length::Counted(count) => {
            let mut bytes = vec![0; crate::guest::host_len(count)];
            mem.read(Va::new(at), &mut bytes).ok().map(|()| bytes)
        }
        Length::Terminated => {
            let mut bytes = mem.read_c_string(Va::new(at), usize::MAX).ok().flatten()?;
            bytes.push(0);
            Some(bytes)
        }
    })
}

/// ゲストの UTF-16 の列 (終わりの 0 まで読むなら、終わりの 0 を含む)。読めなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `Ok(None)`。kome の失敗は `End`
/// - 後: `len` の UTF-16 (-1 なら終わりの 0 を含む) @test(sake::cp932 cp932::the_default_host_matches_windows) @test(sake::ctype ctype::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_units(win: &Windows, env: &mut Env<'_>, at: u32, len: Length) -> Result<Option<Vec<u16>>, End> {
    env.mem(win.process, |mem| {
        let mut units = Vec::new();
        let mut next = Va::new(at);
        loop {
            if let Length::Counted(count) = len
                && units.len() >= crate::guest::host_len(count)
            {
                return Some(units);
            }
            let mut unit = [0; 2];
            mem.read(next, &mut unit).ok()?;
            let unit = u16::from_le_bytes(unit);
            units.push(unit);
            if matches!(len, Length::Terminated) && unit == 0 {
                return Some(units);
            }
            next = next.wrapping_add(2);
        }
    })
}

/// 測った CPINFO の LeadByte の範囲 (下と上の組の並び。0 と 0 の組で終わる) に `byte` が入るか。
///
/// # 契約
/// - 前: なし
/// - 後: 0 と 0 の組より前の、どれかの組の下から上までに `byte` が入れば真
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
/// - 前: なし
/// - 拒む: IsDBCSLeadByteEx の扱わない使い方は `Unsupported`
/// - 後: IsDBCSLeadByteEx(CP_ACP, byte) と同じ値で、最後のエラーを変えない (guest/krkrboot.golden の lead.differ) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — IsDBCSLeadByteEx と同じ
fn is_dbcs_lead_byte(win: &mut Windows, env: &mut Env<'_>, at: At, [byte]: [u32; 1]) -> Result<Reply, End> {
    is_dbcs_lead_byte_ex(win, env, at, [ANSI_PAGES[0], byte])
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の IsDBCSLeadByteEx と同じ値と最後のエラーコード @test(sake::cp932 cp932::the_default_host_matches_windows) @test(sake::acp acp::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーコードを書いた後の kome の失敗
fn is_dbcs_lead_byte_ex(win: &mut Windows, env: &mut Env<'_>, at: At, [code_page, byte]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "IsDBCSLeadByteEx";
    // 引数は BYTE で、上位のバイトは呼ぶ側の残りなので読まない。
    let [byte, ..] = byte.to_le_bytes();
    let lead = match page(API, code_page, win.code_page.number())? {
        Page::Cp932 => cp932::is_lead(byte),
        // 測った CPINFO の LeadByte の範囲 (0 と 0 の組で終わる)。
        Page::Measured(info) => in_lead_ranges(&info.lead_byte, byte),
        Page::Missing => return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE),
    };
    Ok(Reply::Return(if lead { TRUE } else { FALSE }))
}

/// # 契約
/// - 前: なし
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の GetCPInfo と同じ値・最後のエラーコード・CPINFO @test(sake::cp932 cp932::the_default_host_matches_windows) @test(sake::acp acp::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — CPINFO を書けなければ止める
fn get_cp_info(win: &mut Windows, env: &mut Env<'_>, at: At, [code_page, info]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetCPInfo";
    let found = match page(API, code_page, win.code_page.number())? {
        Page::Cp932 => &CP932_INFO,
        Page::Measured(info) => info,
        Page::Missing => return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE),
    };
    // 実機は NULL の出力をエラーで返し、野性は検証せず access violation (membad プローブの cpinfo.*)。
    if info == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE);
    }
    let mut data = Vec::with_capacity(18);
    data.extend(found.max_char_size.to_le_bytes());
    data.extend(found.default_char);
    data.extend(found.lead_byte);
    if let Err(reply) = crate::win::api::write_guest(win, env, at, info, &data)? {
        return Ok(reply);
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
/// - 前: なし
/// - 拒む: 1252 の表に無い文字 (U+0080 から U+009F の制御文字、表の外の文字) は `None`
/// - 後: ASCII と U+00A0 から U+00FF はそのままの値、表の 27 文字は 0x80 から 0x9F のバイト @test(sake::loadstr loadstr::the_default_host_matches_windows)
#[must_use]
pub(crate) fn western(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0xA0..=0xFF => u8::try_from(unit).ok(),
        _ => WESTERN_HIGH.iter().find(|(wide, _)| *wide == unit).map(|(_, byte)| *byte),
    }
}

/// 1252 のバイトの、UTF-16 の一文字 (表の 27 個の他は同じ値。表に文字の無い 0x81・0x8D・0x8F・0x90・0x9D も同じ値)。
///
/// # 契約
/// - 前: なし
/// - 後: 表の 27 個は表の文字、他はバイトと同じ値 @test(sake::charlower charlower::the_default_host_matches_windows)
#[must_use]
pub(crate) fn western_unit(byte: u8) -> u16 {
    // 閉包で選ぶ繰り返し (`find`) の後の組の型紙は Flux が扱いにくいので、`for` で読む。
    for &(unit, high) in &WESTERN_HIGH {
        if high == byte {
            return unit;
        }
    }
    u16::from(byte)
}

/// UTF-16 の文字列を既定の ANSI コードページ `code_page` のバイトにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: そのコードページの表に無い文字 (932 は最も近い文字にもできないもの) があれば `None`
/// - 後: 932 は WideCharToMultiByte(932, 0) と同じバイト、1252 は表のそのままの対応 @test(sake::loadstr loadstr::the_default_host_matches_windows) @test(sake::exename exename::the_default_host_matches_windows)
pub(crate) fn ansi(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    match code_page {
        CodePage::Western => units.iter().map(|unit| western(*unit)).collect(),
        CodePage::Japanese => {
            let filled = encode_into(units, true, b'?', None);
            if filled.used { None } else { Some(filled.bytes) }
        }
    }
}

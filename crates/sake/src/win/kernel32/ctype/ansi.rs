//! A の文字の種類と大文字・小文字の写し (`GetStringTypeA`・`LCMapStringA` の写し)。
//!
//! Windows 実機 (guest/ctypea.golden・guest/lcmapsize.golden・guest/lcmapshort.golden・guest/lcmapwest.golden・guest/lcmappair.golden・guest/lcmappairshort.golden): バイトの列を、地域の ANSI コードページ (日本語は 932、
//! 英語は 1252、0 は実行の既定) の MultiByteToWideChar と同じに UTF-16 にし、W の表を引く。種類は文字ごとに一つの WORD
//! (二バイトの文字も一つ)。写しは同じコードページの WideCharToMultiByte と同じにバイトへ戻し、入れ物が足りなければ、
//! 入る文字まで書いて 0 を返す。

use crate::win::args::{DataLength, LocaleNumber, Number};
use super::{Case, Kind, LCMAP_LOWERCASE, LCMAP_UPPERCASE, look, map, one_error, write_units};
use crate::end::End;
use crate::guest::{Va, overlaps};
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::abi::Guest;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{encode_into, read_bytes, western, western_unit};

/// 932 の既定の文字 (WideCharToMultiByte の `lpDefaultChar` が NULL のとき)。
const DEFAULT_CHAR: u8 = b'?';

/// LCMapStringA が最後のエラーを変えない、最も長い列 (UTF-16 の単位)。これより長い列は、成功すると最後のエラーを 0 にする
/// (guest/lcmapsize.golden)。
const QUIET_UNITS: usize = 128;

/// 測った地域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Region {
    /// この ANSI コードページの地域。
    Known(CodePage),
    /// 実機で ERROR_INVALID_PARAMETER と測った地域。
    Bad,
}

/// 地域 `locale` の ANSI コードページ。0 は実行の既定 `default`。
///
/// # 契約
/// - 拒む: 測っていない地域は `None`
/// - 後: 0x411 は 932、0x409 は 1252、0 は `default`、0x7777 は誤り @test(sake::guests ctypea::the_default_host_matches_windows) @kani(ansi_regions)
///
/// 篩型で絞らない: 地域はどの値でも (測った値で分けるだけ)
pub(super) const fn region(locale: u32, default: CodePage) -> Option<Region> {
    match locale {
        0 => Some(Region::Known(default)),
        0x411 => Some(Region::Known(CodePage::Japanese)),
        0x409 => Some(Region::Known(CodePage::Western)),
        0x7777 => Some(Region::Bad),
        _ => None,
    }
}

/// バイトの列を `code_page` の MultiByteToWideChar (旗 0) と同じ UTF-16 にする。
///
/// # 契約
/// - 拒む: 932 の変換が止まれば内部の不変条件の違反 (置き換える変換は止まらない)
/// - 後: 932 の変換できない組は U+30FB、1252 は表の文字 @test(sake::guests ctypea::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn widened(bytes: &[u8], code_page: CodePage) -> Result<Vec<u16>, End> {
    match code_page {
        CodePage::Western => Ok(bytes.iter().map(|&byte| western_unit(byte)).collect()),
        CodePage::Japanese => cp932::decode(bytes, Invalid::Replace).map_err(|_| crate::win::state("置き換える 932 の変換")),
    }
}

/// 1252 の WideCharToMultiByte の一文字。表に文字の無い 5 個のバイトから読んだ制御文字は、同じバイトに戻る。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字は `None`
/// - 後: 表の文字のバイト、U+0081・U+008D・U+008F・U+0090・U+009D は同じ値、U+0191 (小文字の ƒ の大文字) は最も近い 0x83 @test(sake::guests ctypea::the_default_host_matches_windows) @kani(ansi_western_round_trip)
///
/// 篩型で絞らない: 単位はどの値でも (表を引くだけ)
pub(super) fn western_back(unit: u16) -> Option<u8> {
    match unit {
        0x81 | 0x8D | 0x8F | 0x90 | 0x9D => u8::try_from(unit).ok(),
        0x191 => Some(0x83),
        _ => western(unit),
    }
}

/// 写した単位を `code_page` のバイトに戻したもの。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Narrowed {
    /// 書いた (`room` が `None` なら数えた) バイト。
    pub(super) bytes: Vec<u8>,
    /// 入れ物が足りずに止まった。
    pub(super) short: bool,
}

/// UTF-16 の列を、`room` バイト (`None` なら数えるだけ) の入れ物へ `code_page` で一文字ずつ戻す。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字は `None` (最も近い文字への置き換えは測っていない)
/// - 後: 入る文字までのバイトと、足りずに止まったか。二バイトの文字は分けない @test(sake::guests ctypea::the_default_host_matches_windows) @kani(ansi_narrowed_fits)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub(super) fn narrowed(units: &[u16], code_page: CodePage, room: Option<usize>) -> Option<Narrowed> {
    match code_page {
        CodePage::Japanese => {
            let filled = encode_into(units, CodePage::Japanese, true, DEFAULT_CHAR, room);
            Some(Narrowed { bytes: filled.bytes, short: filled.short })
        }
        CodePage::Western => {
            let mut bytes = Vec::new();
            for &unit in units {
                let byte = western_back(unit)?;
                if room.is_some_and(|room| bytes.len() >= room) {
                    return Some(Narrowed { bytes, short: true });
                }
                bytes.push(byte);
            }
            Some(Narrowed { bytes, short: false })
        }
    }
}

/// `GetStringTypeA(地域, 種類, 列, 長さ, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない種類と地域、-1 より小さい長さ、測っていない誤りの組、読めない・書けないメモリ、列と重なる出力先なら `End`
/// - 後: 列を地域のコードページで UTF-16 にし、文字ごとに実機で測った種類の値を書いて TRUE (長さ -1 は終わりの 0 まで。最後のエラーは変えない)。NULL の列・NULL の出力先・長さ 0・測った誤った地域は FALSE と ERROR_INVALID_PARAMETER、測った誤った種類 (0・3) は FALSE と ERROR_INVALID_FLAGS (何も書かない) @test(sake::guests ctypea::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Number, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn get_string_type_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, kind, text, len, types): (LocaleNumber, Number, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetStringTypeA";
    let known = match kind.0 {
        1 => Some(Kind::Ctype1),
        2 => Some(Kind::Ctype2),
        4 => Some(Kind::Ctype3),
        0 | 3 => None,
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredKind)),
    };
    let region = region(locale.0, ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::UnmeasuredLocale))?;
    let invalid = [
        (text.get() == 0, WinError::INVALID_PARAMETER),
        (types.get() == 0, WinError::INVALID_PARAMETER),
        (len.0 == 0, WinError::INVALID_PARAMETER),
        (region == Region::Bad, WinError::INVALID_PARAMETER),
        (known.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(API, &invalid)? {
        return ctx.fail(error, 0);
    }
    let (Some(kind), Region::Known(code_page)) = (known, region) else { return Err(crate::win::state("確かめた種類と地域")) };
    let bytes = read_bytes(ctx.process(), ctx.env(), text.get(), super::super::codepage::length(API, len.0)?)?.ok_or(unsupported(API, Kernel32Case::UnreadableWritableMemory))?;
    let values: Vec<u16> = widened(&bytes, code_page)?.into_iter().map(|unit| look(kind.table(), unit)).collect();
    if overlaps(sake_mem::guest::Extent { at: text.get(), len: bytes.len() }, sake_mem::guest::Extent { at: types.get(), len: values.len().saturating_mul(2) }) {
        return Err(unsupported(API, Kernel32Case::PartlyOverlappingBuffers));
    }
    if !write_units(ctx, types.get(), &values)? {
        return Err(unsupported(API, Kernel32Case::UnreadableWritableMemory));
    }
    Ok(Reply::Return(TRUE))
}

/// LCMapStringA の写しの引数。
#[derive(Clone, Copy, Debug)]
pub(in crate::win::kernel32) struct Mapping {
    /// 地域。
    pub(in crate::win::kernel32) locale: u32,
    /// 旗。
    pub(in crate::win::kernel32) flags: u32,
    /// 元の列。
    pub(in crate::win::kernel32) text: u32,
    /// 元の長さ (バイト。-1 は終わりの 0 まで)。
    pub(in crate::win::kernel32) len: u32,
    /// 先の入れ物。
    pub(in crate::win::kernel32) dest: u32,
    /// 先の入れ物の大きさ (バイト)。
    pub(in crate::win::kernel32) room: u32,
}

/// `LCMapStringA` の LCMAP_LOWERCASE・LCMAP_UPPERCASE。
///
/// # 契約
/// - 拒む: 測っていない旗と地域、-1 より小さい長さ、NULL でない 0 の入れ物、負の入れ物の大きさ、測っていない誤りの組、1252 の表に無い写し、読めない・書けないメモリ、一部だけ重なる入れ物なら `End`
/// - 後: 列を地域のコードページで UTF-16 にして写し、同じコードページのバイトに戻して書き、バイトの数を返す (NULL の入れ物は数だけ。列と同じ入れ物も書ける)。成功すると、[`QUIET_UNITS`] より長い列は最後のエラーを 0 にし、他は変えない @test(sake::guests lcmapsize::the_default_host_matches_windows)。入れ物が足りなければ入る文字まで書いて 0 と ERROR_INSUFFICIENT_BUFFER。NULL の列・長さ 0・測った誤った地域は 0 と ERROR_INVALID_PARAMETER、旗 0 と両方の旗は 0 と ERROR_INVALID_FLAGS @test(sake::guests ctypea::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Mapping) -> Result<Reply, End>)]
pub(in crate::win::kernel32) fn map_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, mapping: Mapping) -> Result<Reply, End> {
    const BOTH: u32 = LCMAP_LOWERCASE | LCMAP_UPPERCASE;
    let Mapping { locale, flags, text, len, dest, room } = mapping;
    let case = match flags {
        LCMAP_LOWERCASE => Some(Case::Lower),
        LCMAP_UPPERCASE => Some(Case::Upper),
        0 | BOTH => None,
        _ => return Err(unsupported(api, Kernel32Case::OtherMapFlags)),
    };
    let region = region(locale, ctx.core().code_page).ok_or(unsupported(api, Kernel32Case::UnmeasuredLocale))?;
    if (dest == 0) != (room == 0) || room.cast_signed() < 0 {
        return Err(unsupported(api, Kernel32Case::NullBufferAnySize));
    }
    let invalid = [
        (text == 0, WinError::INVALID_PARAMETER),
        (len == 0, WinError::INVALID_PARAMETER),
        (region == Region::Bad, WinError::INVALID_PARAMETER),
        (case.is_none(), WinError::INVALID_FLAGS),
    ];
    if let Some(error) = one_error(api, &invalid)? {
        return ctx.fail(error, 0);
    }
    let (Some(case), Region::Known(code_page)) = (case, region) else { return Err(crate::win::state("確かめた旗と地域")) };
    let bytes = read_bytes(ctx.process(), ctx.env(), text, super::super::codepage::length(api, len)?)?.ok_or(unsupported(api, Kernel32Case::UnreadableWritableMemory))?;
    let units: Vec<u16> = widened(&bytes, code_page)?.into_iter().map(|unit| map(case, unit)).collect();
    let room = (dest != 0).then(|| crate::guest::host_len(room));
    let Narrowed { bytes: written, short } = narrowed(&units, code_page, room).ok_or(unsupported(api, Kernel32Case::CharNotIn1252))?;
    if dest != 0 {
        if dest != text && overlaps(sake_mem::guest::Extent { at: text, len: bytes.len() }, sake_mem::guest::Extent { at: dest, len: written.len() }) {
            return Err(unsupported(api, Kernel32Case::PartlyOverlappingBuffers));
        }
        if crate::win::abi::write_bytes(ctx.process(), ctx.env(), Va::new(dest), &written).or_fault()?.is_err() {
            return Err(unsupported(api, Kernel32Case::UnreadableWritableMemory));
        }
    }
    if short {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    if units.len() > QUIET_UNITS {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let count = u32::try_from(written.len()).map_err(|_| unsupported(api, Kernel32Case::SequenceOver4GiB))?;
    Ok(Reply::Return(count))
}

#[cfg(kani)]
mod proofs;

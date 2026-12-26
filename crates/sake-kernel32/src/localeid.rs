//! 地域の番号と名前の対応 (kernel32 の `LCIDToLocaleName`・`LocaleNameToLCID`・`ConvertDefaultLocale`・`GetSystemDefaultLocaleName`)。
//!
//! Windows 実機 (guest/localeids.golden・guest/localetab.golden) で測った:
//! - 番号と名前の表は、国の無い地域と並べ方の違う地域を含む。国の無い地域は、LOCALE_ALLOW_NEUTRAL_NAMES が無ければ既定の国の地域になる。
//! - 既定の地域を指す番号 ([`is_default`])・NULL の名前・`!x-sys-default-locale` は、設定の既定の地域。
//! - 名前は大文字と小文字を区別せず、表の名前では `_` は `-` と同じ。表に無い名前は、形が正しければ LOCALE_CUSTOM_UNSPECIFIED (0x1000)、正しくなければ誤り。
//! - 表に無い名前の `_` は、決まった所にしか置けない ([`joined`])。ただし正しいと一度答えた名前は覚えられ、その後は `-` を `_` にした名前も正しい (guest/localecache.golden)。
//! - 足りない入れ物には、入る所までの名前と終わりの 0 を書いて ERROR_INSUFFICIENT_BUFFER。GetSystemDefaultLocaleName は 5 単位より小さい入れ物には書かない。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::locale::{UNNUMBERED, id_of, is_default, numbered, same_name};
use sake::win::args::{DataLength, Flags, LocaleNumber};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::kernel32::Kernel32;
use sake::win::kernel32::folders::Chars;
use crate::localename::default_locale_name;
use crate::lookup::read_units;
use sake::win::kernel32::names::NamePage;
use crate::nls::default_locale;
use sake::win::kernel32::path::terminated;

/// 地域の番号の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "ConvertDefaultLocale", convert_default_locale),
    api!(Kernel32, "GetSystemDefaultLocaleName", get_system_default_locale_name),
    api!(Kernel32, "LCIDToLocaleName", lcid_to_locale_name),
    api!(Kernel32, "LocaleNameToLCID", locale_name_to_lcid),
];


/// LOCALE_ALLOW_NEUTRAL_NAMES。
const ALLOW_NEUTRAL: u32 = 0x0800_0000;
/// LOCALE_CUSTOM_DEFAULT。
const CUSTOM_DEFAULT: u32 = 0xC00;
/// 既定の地域を指す名前 (LOCALE_NAME_SYSTEM_DEFAULT)。
const SYSTEM_DEFAULT_NAME: &str = "!x-sys-default-locale";
/// GetSystemDefaultLocaleName が書き始める入れ物の大きさ。
const DEFAULT_ROOM: u32 = 5;

/// `LocaleNameToLCID(名前, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎる名前は `Unsupported`。読めなければアクセス違反の返事
/// - 後: NULL と `!x-sys-default-locale` は既定の地域の番号、他は [`id_of`] の番号で、最後のエラーは変えない。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗と、形の正しくない名前は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn locale_name_to_lcid(ctx: &mut Ctx<'_, '_, Kernel32>, (name, flags): (Va, Flags)) -> Result<Reply, End> {
    if flags.0 & !ALLOW_NEUTRAL != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let code_page = ctx.core().code_page;
    let name = match read_units(ctx, "LocaleNameToLCID", Chars::Wide, NamePage::ansi(code_page), name.get())? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let found = match name.as_deref() {
        Some(name) if !same_name(name, SYSTEM_DEFAULT_NAME) => id_of(&mut ctx.dll_mut().accepted_names, name, flags.0 != 0),
        Some(_) | None => Some(default_locale(ctx)),
    };
    match found {
        Some(id) => Ok(Reply::Return(id)),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// `LCIDToLocaleName(番号, 名前, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 大きさ 0 なら要る単位の数、収まれば名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗・表に無い番号・負の大きさ・大きさのある NULL の入れ物は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests localetab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn lcid_to_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (id, out, size, flags): (LocaleNumber, Va, DataLength, Flags)) -> Result<Reply, End> {
    let name = if is_default(id.0) {
        Some(default_locale_name(ctx.core().code_page))
    } else {
        numbered(id.0).map(|known| if flags.0 == 0 { known.specific_name } else { known.name })
    };
    match name {
        Some(name) if flags.0 & !ALLOW_NEUTRAL == 0 && size.0.cast_signed() >= 0 && (out.get() != 0 || size.0 == 0) => {
            if size.0 == 0 {
                return needed("LCIDToLocaleName", name).map(Reply::Return);
            }
            write_name(ctx, "LCIDToLocaleName", name, out.get(), size.0)
        }
        Some(_) | None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// 名前 `name` と終わりの 0 の単位の数。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは `api` の `Unsupported`
/// - 後: 名前の長さに 1 を足した数 @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (数えるだけ)
fn needed(api: &'static str, name: &str) -> Result<u32, End> {
    u32::try_from(name.len().saturating_add(1)).map_err(|_| unsupported(api, Kernel32Case::TextTooLong))
}

/// ASCII の名前 `name` を、0 でない `size` 単位の入れ物 `out` に書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 収まれば名前と終わりの 0 を書いてその数、収まらなければ `size` - 1 単位と終わりの 0 を書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str, u32, u32) -> Result<Reply, End>)]
fn write_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, out: u32, size: u32) -> Result<Reply, End> {
    let count = needed(api, name)?;
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.truncate(sake::guest::host_len(size.saturating_sub(1)));
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &terminated(&units))? {
        return Ok(reply);
    }
    if count > size {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count))
}

/// `ConvertDefaultLocale(番号)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 既定の地域を指す番号は既定の地域の番号、国の無い地域は国のある地域の番号 (番号が無ければ LOCALE_CUSTOM_DEFAULT)、他はそのままの番号。最後のエラーは変えない @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber,)) -> Result<Reply, End>)]
fn convert_default_locale(ctx: &mut Ctx<'_, '_, Kernel32>, (id,): (LocaleNumber,)) -> Result<Reply, End> {
    if is_default(id.0) {
        return Ok(Reply::Return(default_locale(ctx)));
    }
    Ok(Reply::Return(match numbered(id.0) {
        // 国のある地域に番号が無ければ LOCALE_CUSTOM_DEFAULT。
        Some(known) if known.specific_id == UNNUMBERED => CUSTOM_DEFAULT,
        Some(known) => known.specific_id,
        None => id.0,
    }))
}

/// `GetSystemDefaultLocaleName(名前, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けなければ (NULL を含む) アクセス違反の返事
/// - 後: 収まれば既定の地域の名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。負の大きさは 0 と ERROR_INVALID_PARAMETER、5 単位より小さければ書かずに、収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn get_system_default_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (out, size): (Va, DataLength)) -> Result<Reply, End> {
    if size.0.cast_signed() < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if size.0 < DEFAULT_ROOM {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    write_name(ctx, "GetSystemDefaultLocaleName", default_locale_name(ctx.core().code_page), out.get(), size.0)
}


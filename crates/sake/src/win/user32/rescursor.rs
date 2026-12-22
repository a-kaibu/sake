//! 実行ファイルと DLL の資源のカーソル (LoadCursorA(モジュール, 名前))。
//!
//! Windows 実機 (guest/rescursor.golden、資源は guest/rescursor.rc) で測った規則:
//! - RT_GROUP_CURSOR の名前 (大文字と小文字を区別しない) か番号で引き、在れば最後のエラーを 0 にしてカーソルを返す。
//!   同じモジュールの同じ名前には何度でも同じハンドル (共有のカーソル)、同じ像を指す別の名前には別のハンドル。
//! - 共有のカーソルの DestroyCursor は今のカーソルでも TRUE を返し、消えない (後の LoadCursorA も同じハンドル)。
//! - 無い名前と番号 (RT_CURSOR の像の番号やシステムのカーソルの番号も) は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND。
//!   アイコンの組の無いモジュールの LoadIconA も同じ。
//! - LoadIconA も (guest/resicon.golden、資源は guest/resicon.rc) RT_GROUP_ICON の名前か番号で引き、在れば最後のエラーを 0 に
//!   して (モジュール, 名前) ごとの共有のハンドルを返す。無い名前と像の番号は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND、
//!   アイコンの組の名前の LoadCursorA も同じ。DestroyIcon は TRUE を返して最後のエラーを変えず、消えない。
//!
//! 測った像は 32x32 の白黒か 256 色 (guest/cursor8.golden、資源は guest/cursor8.rc) の一つだけの組 (BITMAPINFOHEADER、色の表、
//! 像の面、AND の面)。カーソルの形は CreateCursor と同じ形 (上から下への行、2 バイトの境) で覚える。

#[cfg(kani)]
mod proofs;

use crate::win::cases::User32Case;
use crate::win::abi::{self, Guest};
use super::cursor::{Cursor, Hcursor, Xor};
use crate::guest::host_len;
use crate::win::gdi32::surface::{Depth, Layout, Quad, from_raw, to_raw};
use crate::end::End;
use crate::guest::Va;
use crate::pe::{Data, Key};
use crate::win::api::{At, unsupported};
use crate::win::error::WinError;
use crate::win::ctx::Ctx;
use crate::win::{Core, Env, Reply};
use kome::ProcessId;
use super::{Encoding, User};

/// RT_CURSOR。
const RT_CURSOR: u16 = 1;
/// RT_GROUP_CURSOR。
const RT_GROUP_CURSOR: u16 = 12;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;
/// 測った像の幅と高さ。
const MEASURED_SIDE: u32 = 32;
/// 測った組の見出しの大きさ (reserved・type・count) と、一つの項目の大きさ。
const GROUP_HEADER: usize = 6;
const GROUP_ENTRY: usize = 14;
/// RT_CURSOR の内容の初めの熱点の大きさ。
const HOTSPOT: usize = 4;
/// BITMAPINFOHEADER の大きさ。
const INFO_LEN: usize = 40;
/// 読む像の最も大きいバイト数 (256 色の像: 熱点、BITMAPINFOHEADER、256 色の表、1024 画素、AND の面)。
const IMAGE_LIMIT: u32 = 4 + 40 + 256 * 4 + MEASURED_SIDE * MEASURED_SIDE + MEASURED_SIDE * MEASURED_SIDE / 8;

/// 名前の引数の読み方。
enum Name {
    /// 資源の名前か番号。
    Key(Key),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// "#" で始まる資源の名前の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hash {
    /// "#" に続く十進の数を番号として読む (FindResourceA、guest/findres.golden の find.hash_type・find.hash_name)。
    Number,
    /// 測っていないので断る。
    Refuse,
}

/// # 契約
/// - 拒む: ASCII でない名前、256 バイトを超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、`Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前。読めなければ access violation の答え @test(the_rescursor_scenario_translated_matches_windows) @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32, Hash) -> Result<Name, End>)]
fn read_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Name, End> {
    let text = match super::api::guest_name(process, env, at, api, name)? {
        Ok(Ok(text)) => text,
        Ok(Err(id)) => return Ok(Name::Key(Key::Id(id))),
        Err(reply) => return Ok(Name::Raise(reply)),
    };
    if !text.is_ascii() {
        return Err(unsupported(api, User32Case::NonAsciiResourceName));
    }
    ascii_key(api, &text, hash).map(Name::Key)
}

/// ASCII の資源の名前 `text` の鍵。
///
/// # 契約
/// - 前: `text` は ASCII
/// - 拒む: `Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: `Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前 @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8], Hash) -> Result<Key, End>)]
fn ascii_key(api: &'static str, text: &[u8], hash: Hash) -> Result<Key, End> {
    if let Some(digits) = text.strip_prefix(b"#") {
        return match hash {
            Hash::Refuse => Err(unsupported(api, User32Case::ResourceNameWithHash)),
            Hash::Number => hashed_id(digits).map(Key::Id).ok_or(unsupported(api, User32Case::ResourceNameHashNotDecimal)),
        };
    }
    Ok(Key::Name(text.to_ascii_uppercase().iter().map(|byte| u16::from(*byte)).collect()))
}

/// 資源の UTF-16 の名前の最も長い語の数 (終わりの 0 を含めない)。A の名前と同じ 256 バイトの決まりに揃える。
const WIDE_NAME_LIMIT: usize = 255;

/// UTF-16 の資源の名前 (FindResourceW) の鍵 ([`key_of`] の UTF-16 の形)。
///
/// # 契約
/// - 拒む: ASCII でない名前、255 語を超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、他は [`ascii_key`] と同じ。読めなければ access violation の答え @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32, Hash) -> Result<Result<Key, Reply>, End>)]
pub(crate) fn wide_key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    let [low, high, 0, 0] = name.to_le_bytes() else {
        return wide_text_key(process, env, at, api, name, hash);
    };
    Ok(Ok(Key::Id(u16::from_le_bytes([low, high]))))
}

/// [`wide_key_of`] の、HIWORD が 0 でない名前 (UTF-16 の文字列) の鍵。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む文字列なら `End`
/// - 後: [`ascii_key`] と同じ。読めなければ access violation の答え @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32, Hash) -> Result<Result<Key, Reply>, End>)]
fn wide_text_key(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    let text = match abi::read_wide(process, env, Va::new(name), WIDE_NAME_LIMIT.saturating_add(1)).or_raise(at)? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, User32Case::NameOver256Bytes)),
        Err(reply) => return Ok(Err(reply)),
    };
    let text: Vec<u8> = text.units().iter().map(|unit| ascii_unit(*unit)).collect::<Option<_>>().ok_or(unsupported(api, User32Case::NonAsciiResourceName))?;
    ascii_key(api, &text, hash).map(Ok)
}

/// UTF-16 の名前の一語の ASCII のバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の語なら `None`
/// - 後: 0x7F までの語はそのバイト @kani(resource_wide_ascii_units) @test(sake::guests findresw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (範囲を比べるだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
#[must_use]
const fn ascii_unit(unit: u16) -> Option<u8> {
    if unit < 0x80 { Some(unit.to_le_bytes()[0]) } else { None }
}

/// クラスのメニューの名前 (WNDCLASSA の lpszMenuName)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuName {
    /// 番号か ASCII の名前の資源の鍵。
    Key(Key),
    /// ASCII でない名前のバイト (体験版 0b71 は Shift_JIS の題名を書く)。名前つきのメニューの資源の無いモジュールでは、
    /// どの綴りとも一致しない (Windows 実機 guest/classnomenu.golden の sjis)。
    NonAscii(Vec<u8>),
}

/// クラスのメニューの名前を読む。
///
/// # 契約
/// - 拒む: 256 バイトを超える名前、"#" で始まる ASCII の名前なら `End`
/// - 後: HIWORD が 0 なら番号の鍵、ASCII の名前は大文字にした名前の鍵、他は名前のバイト。読めなければ access violation の答え @test(sake::guests classmenu::the_default_host_matches_windows) @test(sake::guests classnomenu::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<MenuName, Reply>, End>)]
pub(crate) fn menu_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Result<MenuName, Reply>, End> {
    Ok(Ok(match super::api::guest_name(process, env, at, api, name)? {
        Ok(Ok(text)) if text.is_ascii() => MenuName::Key(ascii_key(api, &text, Hash::Refuse)?),
        Ok(Ok(text)) => MenuName::NonAscii(text),
        Ok(Err(id)) => MenuName::Key(Key::Id(id)),
        Err(reply) => return Ok(Err(reply)),
    }))
}

/// W 版で登録するクラスのメニューの名前を読む。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前 ("#" で始まる名前も) なら `End`
/// - 後: HIWORD が 0 なら番号の鍵、他は大文字にした名前の鍵。読めなければ access violation の答え @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<MenuName, Reply>, End>)]
pub(crate) fn wide_menu_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Result<MenuName, Reply>, End> {
    Ok(wide_key_of(process, env, at, api, name, Hash::Refuse)?.map(MenuName::Key))
}

/// [`read_name`] の名前か、読めなかったときの access violation の答え。
///
/// # 契約
/// - 拒む: [`read_name`] の拒むものなら `End`
/// - 後: 名前か番号の鍵、読めなければ access violation の答え @test(the_rescursor_scenario_translated_matches_windows) @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32, Hash) -> Result<Result<Key, Reply>, End>)]
pub(crate) fn key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match read_name(process, env, at, api, name, hash)? {
        Name::Key(key) => Ok(key),
        Name::Raise(reply) => Err(reply),
    })
}

/// 文脈のスレッドから読む、文字種 `encoding` の資源の名前 ([`key_of`]・[`wide_key_of`]。`#` で始まる名前は断る)。
///
/// # 契約
/// - 拒む: [`key_of`]・[`wide_key_of`] の拒むもの
/// - 後: A 版は [`key_of`]、W 版は [`wide_key_of`] と同じ @test(sake::guests loadiconw::the_default_host_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, &str, u32) -> Result<Result<Key, Reply>, End>)]
fn name_key(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, api: &'static str, name: u32) -> Result<Result<Key, Reply>, End> {
    let at = ctx.at();
    match encoding {
        Encoding::Ansi => key_of(ctx.process(), ctx.env(), at, api, name, Hash::Refuse),
        Encoding::Wide => wide_key_of(ctx.process(), ctx.env(), at, api, name, Hash::Refuse),
    }
}

/// "#" の後の十進の数字の番号。
///
/// # 契約
/// - 拒む: 空、十進の数字でない文字、16 ビットを超える数なら `None`
/// - 後: 十進の数の番号 @test(sake::guests findres::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<u16>)]
fn hashed_id(digits: &[u8]) -> Option<u16> {
    if digits.is_empty() {
        return None;
    }
    let mut value: u16 = 0;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u16::from(digit.wrapping_sub(b'0')))?;
    }
    Some(value)
}

/// モジュール `module` の資源の、言語が一つの在りか。
///
/// # 契約
/// - 拒む: 資源のディレクトリの無いモジュールか、複数の言語なら `End`
/// - 後: 一つの言語の在りか、無ければ `None` @test(the_rescursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Core, &str, u32, u16, &Key) -> Result<Option<Data>, End>)]
pub(super) fn single(core: &Core, api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<Data>, End> {
    let Ok(Some(resources)) = core.resources_of(module) else {
        return Err(unsupported(api, User32Case::ModuleWithoutResources));
    };
    one_language(api, resources.languages(&Key::Id(kind), name))
}

/// 言語ごとの在りかのうち、ただ一つのもの。
///
/// # 契約
/// - 拒む: 複数の言語なら `End`
/// - 後: 一つの言語の在りか、無ければ `None` @test(the_rescursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&str, &[Data]) -> Result<Option<Data>, End>)]
pub(crate) fn one_language(api: &'static str, languages: &[Data]) -> Result<Option<Data>, End> {
    match languages {
        [] => Ok(None),
        [data] => Ok(Some(*data)),
        _ => Err(unsupported(api, User32Case::MultilingualResource)),
    }
}

/// 資源を引く関数のモジュール (NULL なら実行ファイル) と名前の引数を読む。
///
/// # 契約
/// - 拒む: [`read_name`] の拒むものなら `End`
/// - 後: (モジュール、名前) か、名前を読めなかったときの access violation の答え @test(sake::guests accel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, [u32; 2]) -> Result<Result<(u32, Key), Reply>, End>)]
pub(super) fn resource_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, [module, name]: [u32; 2]) -> Result<Result<(u32, Key), Reply>, End> {
    let module = if module == 0 { ctx.core().image_base } else { module };
    Ok(name_key(ctx, Encoding::Ansi, api, name)?.map(|key| (module, key)))
}

/// [`resource_key`] の、UTF-16 の名前のもの ("#" と十進の数は番号)。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒むものなら `End`
/// - 後: (モジュール、名前) か、名前を読めなかったときの access violation の答え @test(sake::guests accelmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, [u32; 2]) -> Result<Result<(u32, Key), Reply>, End>)]
pub(super) fn wide_resource_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, [module, name]: [u32; 2]) -> Result<Result<(u32, Key), Reply>, End> {
    let module = if module == 0 { ctx.core().image_base } else { module };
    let at = ctx.at();
    Ok(wide_key_of(ctx.process(), ctx.env(), at, api, name, Hash::Number)?.map(|key| (module, key)))
}

/// 表の資源 (アクセラレータの表・メニュー) の読む最も大きいバイト数。
const TABLE_LIMIT: u32 = 0x1_0000;

/// モジュール `module` の種類 `kind`・名前 `name` の表の資源 (言語が一つ) の内容のバイト。
///
/// # 契約
/// - 拒む: [`single`] の拒むもの、[`TABLE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 在れば内容の番地とバイト、無ければ `None` @test(sake::guests accel::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Core, &mut Env, &str, u32, u16, &Key) -> Result<Option<(u32, Vec<u8>)>, End>)]
pub(super) fn table_bytes(core: &Core, env: &mut Env<'_>, api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<(u32, Vec<u8>)>, End> {
    let Some(data) = single(core, api, module, kind, name)? else {
        return Ok(None);
    };
    if data.size > TABLE_LIMIT {
        return Err(unsupported(api, User32Case::TableResourceTooLarge));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    let at = module.wrapping_add(data.rva);
    if abi::read_into(core.process, env, Va::new(at), &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnreadableTableResource));
    }
    Ok(Some((at, bytes)))
}

/// モジュールの資源の内容のバイト。
///
/// # 契約
/// - 拒む: [`IMAGE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 内容のバイト @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Core, &mut Env, &str, u32, Data) -> Result<Vec<u8>, End>)]
fn bytes_of(core: &Core, env: &mut Env<'_>, api: &'static str, module: u32, data: Data) -> Result<Vec<u8>, End> {
    if data.size > IMAGE_LIMIT {
        return Err(unsupported(api, User32Case::CursorResourceTooLarge));
    }
    let mut bytes = vec![0u8; crate::guest::host_len(data.size)];
    if abi::read_into(core.process, env, Va::new(module.wrapping_add(data.rva)), &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnreadableCursorResource));
    }
    Ok(bytes)
}

/// # 契約
/// - 後: `bytes` の `at` からの little endian の 16 ビット (外なら 0)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> u16)]
pub(super) fn word(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at.saturating_add(2)).and_then(|pair| pair.try_into().ok()).map_or(0, u16::from_le_bytes)
}

/// # 契約
/// - 後: `bytes` の `at` からの little endian の 32 ビット (外なら 0)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> u32)]
pub(super) fn dword(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at.saturating_add(4)).and_then(|quad| quad.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// RT_GROUP_CURSOR の内容から、一つだけの像の RT_CURSOR の番号。
///
/// # 契約
/// - 拒む: カーソルの組でない見出し、一つでない像の数なら `End`
/// - 後: 項目に書いた大きさに関わらず、像の番号 @test(the_rescursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<u16, End>)]
fn image_id(api: &'static str, group: &[u8]) -> Result<u16, End> {
    if group.len() < GROUP_HEADER.saturating_add(GROUP_ENTRY) || word(group, 0) != 0 || word(group, 2) != 2 {
        return Err(unsupported(api, User32Case::BrokenCursorSet));
    }
    if word(group, 4) != 1 {
        return Err(unsupported(api, User32Case::CursorSetMultiImage));
    }
    // 一つだけの項目は、書いた大きさ・面・色に関わらずその像を使う (guest/rescursor.golden の krkr.form・wide.form)。
    Ok(word(group, GROUP_HEADER.saturating_add(12)))
}

/// RT_CURSOR の内容 (熱点と DIB) からカーソルの形を作る。
///
/// # 契約
/// - 拒む: 短い内容か、白黒と 256 色の他の、[`dib_shape`] の拒む DIB なら `End`
/// - 後: 熱点と [`dib_shape`] の形 @test(the_rescursor_scenario_translated_matches_windows) @test(sake::guests cursor8::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Cursor, End>)]
fn shape(api: &'static str, image: &[u8]) -> Result<Cursor, End> {
    let dib = image.get(HOTSPOT..).ok_or(unsupported(api, User32Case::ShortCursorImage))?;
    dib_shape((word(image, 0), word(image, 2)), dib, Depth::Indexed8).map_err(|case| unsupported(api, case))
}

/// カーソルの DIB (BITMAPINFOHEADER・色表・XOR の面・AND の面、下の行から) の形。資源 (RT_CURSOR) と .cur のファイルで同じ。`colored` は白黒の他に受ける深さ。
///
/// # 契約
/// - 拒む: 32x32 の白黒か `colored` の圧縮の無い DIB (色の数の欄は 0 か、ビット数の全ての色の数) でなければ `CursorNot32x32Mono`、色表か面に足りなければ `ShortCursorImage`
/// - 後: 熱点 `hot`、大きさ、上から下への行の AND と XOR の面 (`colored` は色表の色) @test(the_rescursor_scenario_translated_matches_windows) @test(sixteen_color_cursor_files_keep_their_pixels) @test(sake::guests cursor8::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn((u16, u16), &[u8], Depth) -> Result<Cursor, User32Case>)]
pub(super) fn dib_shape(hot: (u16, u16), dib: &[u8], colored: Depth) -> Result<Cursor, User32Case> {
    let depth = match word(dib, 14) {
        1 => Depth::Indexed1,
        bits if bits == colored.bits() => colored,
        _ => return Err(User32Case::CursorNot32x32Mono),
    };
    let fits = dword(dib, 0) == 40
        && dword(dib, 4) == MEASURED_SIDE
        && dword(dib, 8) == MEASURED_SIDE.saturating_mul(2)
        && word(dib, 12) == 1
        && dword(dib, 16) == 0
        && [0, 1 << depth.bits()].contains(&dword(dib, 32));
    let side = MEASURED_SIDE.cast_signed();
    let (Some(xor), Some(mask), true) = (Layout::new(side, side, depth), Layout::new(side, side, Depth::Indexed1), fits) else {
        return Err(User32Case::CursorNot32x32Mono);
    };
    let parts = image_parts(xor, mask);
    let (Some(table), Some(xor_plane), Some(and_plane)) = (dib.get(parts.table), dib.get(parts.xor), dib.get(parts.and)) else {
        return Err(User32Case::ShortCursorImage);
    };
    let xor = if depth == Depth::Indexed1 {
        Xor::Mono(from_top(xor_plane, xor))
    } else {
        Xor::Color(colors_from_top(xor_plane, xor, table).ok_or(User32Case::ShortCursorImage)?)
    };
    Ok(Cursor { hot: (i32::from(hot.0), i32::from(hot.1)), size: (MEASURED_SIDE, MEASURED_SIDE), and: from_top(and_plane, mask), xor })
}

/// カーソルの DIB の中の、色表と二つの面の範囲。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ImageParts {
    table: std::ops::Range<usize>,
    xor: std::ops::Range<usize>,
    and: std::ops::Range<usize>,
}

/// XOR の面の並び `xor` と AND の面の並び `mask` のカーソルの DIB の、色表と面の範囲。
///
/// # 契約
/// - 後: 見出しの後に、色表 (ビット数の色を 4 バイトずつ)、XOR の面、AND の面が隙間なく続く @kani(cursor_image_parts) @test(sixteen_color_cursor_files_keep_their_pixels)
#[flux_rs::spec(fn(Layout, Layout) -> ImageParts)]
fn image_parts(xor: Layout, mask: Layout) -> ImageParts {
    let table = INFO_LEN.saturating_add(4usize.saturating_mul(1 << xor.depth().bits().min(8)));
    let planes = table.saturating_add(host_len(xor.bytes()));
    let end = planes.saturating_add(host_len(mask.bytes()));
    ImageParts { table: INFO_LEN..table, xor: table..planes, and: planes..end }
}

/// 下の行から並ぶ面 `plane` を、上の行から並べ直す。
///
/// # 契約
/// - 後: 行の順だけを逆にした面 @test(sixteen_color_cursor_files_keep_their_pixels)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べ直すだけ)
#[flux_rs::spec(fn(&[u8], Layout) -> Vec<u8>)]
fn from_top(plane: &[u8], layout: Layout) -> Vec<u8> {
    let mut out = Vec::with_capacity(plane.len());
    for row in plane.chunks_exact(host_len(layout.stride()).max(1)).rev() {
        out.extend_from_slice(row);
    }
    out
}

/// 色表 `table` (BGR と予約の 4 バイトずつ) のある面 `plane` の色を、上の行から並べる。
///
/// # 契約
/// - 拒む: 面か色表が足りなければ `None`
/// - 後: 画素ごとの 0x00RRGGBB @test(sixteen_color_cursor_files_keep_their_pixels)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Layout, &[u8]) -> Option<Vec<u32>>)]
fn colors_from_top(plane: &[u8], layout: Layout, table: &[u8]) -> Option<Vec<u32>> {
    let palette: Vec<Quad> = table.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect();
    let band = layout.band(0, layout.height())?;
    let mut out = Vec::with_capacity(host_len(layout.width().saturating_mul(layout.height())));
    for y in 0..layout.height() {
        for x in 0..layout.width() {
            let color = from_raw(band.get(plane, x, y)?, layout.depth(), &palette)?;
            out.push(to_raw(color, Depth::Rgb32, &[])?);
        }
    }
    Some(out)
}

/// LoadCursorA(モジュール, 名前) の資源のディレクトリのあるモジュール。
///
/// # 契約
/// - 拒む: [`read_name`]・[`single`]・[`image_id`]・[`shape`] の拒むもの、像の無い組、ハンドルが尽きれば `End`
/// - 後: 在る組は最後のエラーを 0 にして (モジュール, 名前) ごとの共有のハンドルを返す。無い組は NULL と ERROR_RESOURCE_TYPE_NOT_FOUND @test(the_rescursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前と内容を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn load(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, api: &'static str, module: u32, name: u32) -> Result<Reply, End> {
    let key = match name_key(ctx, encoding, api, name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    if let Some(handle) = ctx.dll().cursors.loaded.get(&(module, key.clone())).copied() {
        return ctx.fail(WinError::SUCCESS, handle.0);
    }
    let (user, core, env) = ctx.parts();
    let Some(group) = single(core, api, module, RT_GROUP_CURSOR, &key)? else {
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    };
    let id = image_id(api, &bytes_of(core, env, api, module, group)?)?;
    let Some(image) = single(core, api, module, RT_CURSOR, &Key::Id(id))? else {
        return Err(unsupported(api, User32Case::CursorSetWithoutImage));
    };
    let cursor = shape(api, &bytes_of(core, env, api, module, image)?)?;
    let handle = user.cursors.insert(cursor).ok_or(unsupported(api, User32Case::CursorHandlesExhausted))?;
    user.cursors.loaded.insert((module, key), handle);
    ctx.fail(WinError::SUCCESS, handle.0)
}

/// 共有の資源のアイコンか。
///
/// # 契約
/// - 後: LoadIconA が資源のアイコンの組に振った共有のハンドルなら真 @test(the_resicon_scenario_translated_matches_windows)
#[must_use]
pub fn is_loaded_icon(user: &User, handle: Hcursor) -> bool {
    user.cursors.is_shared_icon(handle)
}

/// 共有の資源のカーソルか。
///
/// # 契約
/// - 後: LoadCursorA が資源から作った共有のハンドルなら真 @test(the_rescursor_scenario_translated_matches_windows)
#[must_use]
pub fn is_loaded(user: &User, handle: Hcursor) -> bool {
    user.cursors.loaded.values().any(|loaded| *loaded == handle)
}

/// LoadIconA・LoadIconW・LoadImageA の (モジュール, 名前) の共有の大きさ `size` のアイコン。資源のディレクトリのあるモジュール。
///
/// # 契約
/// - 拒む: [`read_name`]・[`single`] の拒むもの、ハンドルが尽きれば `End`
/// - 後: 在るアイコンの組は最後のエラーを 0 にして (モジュール, 名前, 大きさ) ごとの共有のハンドルを返す (番号と名前は別の組なら別のハンドル)。無い組 (像の番号も) とアイコンの組の無いモジュールは NULL と ERROR_RESOURCE_TYPE_NOT_FOUND @test(the_rescursor_scenario_translated_matches_windows) @test(the_resicon_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, &str, (u32, u32), super::cursor::IconSize) -> Result<Reply, End>)]
pub(super) fn load_icon(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, api: &'static str, (module, name): (u32, u32), size: super::cursor::IconSize) -> Result<Reply, End> {
    let key = match name_key(ctx, encoding, api, name)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    if let Some(handle) = ctx.dll().cursors.shared_icon(module, &key, size) {
        return ctx.fail(WinError::SUCCESS, handle.0);
    }
    if single(ctx.core(), api, module, RT_GROUP_ICON, &key)?.is_none() {
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    let handle = ctx.dll_mut().cursors.insert_icon(module, key, size).ok_or(unsupported(api, User32Case::IconHandlesExhausted))?;
    ctx.fail(WinError::SUCCESS, handle.0)
}

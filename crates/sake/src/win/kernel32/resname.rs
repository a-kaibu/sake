//! 資源の名前の読み方: 名前の引数 (番号か文字列) を資源のディレクトリの鍵にする。FindResource と、その上に載る user32 の
//! LoadCursor・LoadMenu などが同じ読み方をする (guest/findres.golden・guest/findresw.golden・guest/rescursor.golden)。

#[cfg(kani)]
mod proofs;

use kome::ProcessId;
use sake_isa::MemFault;

use crate::win::kernel32::folders::Chars;
use crate::end::End;
use crate::guest::Va;
use crate::pe::{Data, Key};
use crate::win::abi::{self, Guest};
use crate::win::api::{At, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::{Env, Reply, access_violation};

/// "#" で始まる資源の名前の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    /// "#" に続く十進の数を番号として読む (FindResourceA、guest/findres.golden の find.hash_type・find.hash_name)。
    Number,
    /// 測っていないので断る。
    Refuse,
}

/// ANSI の資源の名前 (FindResourceA・LoadCursorA) の鍵。
///
/// # 契約
/// - 拒む: ASCII でない名前、256 バイトを超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、他は [`ascii_key`] と同じ。読めなければ access violation の答え @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests rescursor::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32, Hash) -> Result<Result<Key, Reply>, End>)]
pub fn key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match caught_key_of(process, env, api, name, hash)? {
        Ok(key) => Ok(key),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// [`key_of`] の、読めない番地を呼び出し元に返す形 (自分で受ける関数が使う)。
///
/// # 契約
/// - 拒む: [`key_of`] と同じ
/// - 後: [`key_of`] と同じ鍵。読めなければその失敗 @test(sake::guests enumres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, Hash) -> Result<Result<Key, MemFault>, End>)]
pub fn caught_key_of(process: ProcessId, env: &mut Env<'_>, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, MemFault>, End> {
    if let [low, high, 0, 0] = name.to_le_bytes() {
        return Ok(Ok(Key::Id(u16::from_le_bytes([low, high]))));
    }
    let text = match abi::read_name(process, env, Va::new(name), NAME_LIMIT, unsupported(api, Kernel32Case::ResourceNameTooLong)).or_fault()? {
        Ok(text) => text,
        Err(fault) => return Ok(Err(fault)),
    };
    if !text.is_ascii() {
        return Err(unsupported(api, Kernel32Case::NonAsciiResourceName));
    }
    ascii_key(api, &text, hash).map(Ok)
}

/// [`Chars`] の形の資源の名前の鍵。"#" に続く十進の数は番号 (FindResource と同じ)。
///
/// # 契約
/// - 拒む: [`key_of`] の拒む名前と、読めない番地
/// - 後: 鍵 @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
pub fn readable_key(process: ProcessId, env: &mut Env<'_>, api: &'static str, (chars, name): (Chars, u32)) -> Result<Key, End> {
    let read = match chars {
        Chars::Ansi => caught_key_of(process, env, api, name, Hash::Number)?,
        Chars::Wide => caught_wide_key_of(process, env, api, name, Hash::Number)?,
    };
    read.map_err(|MemFault { .. }| unsupported(api, Kernel32Case::UnreadableResourceName))
}

/// ASCII の資源の名前 `text` の鍵。
///
/// # 契約
/// - 前: `text` は ASCII
/// - 拒む: `Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: `Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前 @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
pub fn ascii_key(api: &'static str, text: &[u8], hash: Hash) -> Result<Key, End> {
    if let Some(digits) = text.strip_prefix(b"#") {
        return match hash {
            Hash::Refuse => Err(unsupported(api, Kernel32Case::ResourceNameWithHash)),
            Hash::Number => hashed_id(digits).map(Key::Id).ok_or(unsupported(api, Kernel32Case::ResourceNameHashNotDecimal)),
        };
    }
    Ok(Key::Name(text.to_ascii_uppercase().iter().map(|byte| u16::from(*byte)).collect()))
}

/// 資源の名前の最も長いバイト数か語の数 (終わりの 0 を含めない)。
const NAME_LIMIT: usize = 255;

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
pub fn wide_key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match caught_wide_key_of(process, env, api, name, hash)? {
        Ok(key) => Ok(key),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// [`wide_key_of`] の、読めない番地を呼び出し元に返す形。
///
/// # 契約
/// - 拒む: [`wide_key_of`] と同じ
/// - 後: [`wide_key_of`] と同じ鍵。読めなければその失敗 @test(sake::guests enumres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(ProcessId, &mut Env, &str, u32, Hash) -> Result<Result<Key, MemFault>, End>)]
pub fn caught_wide_key_of(process: ProcessId, env: &mut Env<'_>, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, MemFault>, End> {
    if let [low, high, 0, 0] = name.to_le_bytes() {
        return Ok(Ok(Key::Id(u16::from_le_bytes([low, high]))));
    }
    let text = match abi::read_wide(process, env, Va::new(name), NAME_LIMIT.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, Kernel32Case::ResourceNameTooLong)),
        Err(fault) => return Ok(Err(fault)),
    };
    let text: Vec<u8> = text.units().iter().map(|unit| ascii_unit(*unit)).collect::<Option<_>>().ok_or(unsupported(api, Kernel32Case::NonAsciiResourceName))?;
    ascii_key(api, &text, hash).map(Ok)
}

/// UTF-16 の名前の一語の ASCII のバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の語なら `None`
/// - 後: 0x7F までの語はそのバイト @kani(resource_wide_ascii_units) @test(sake::guests findresw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (範囲を比べるだけ)
#[must_use]
const fn ascii_unit(unit: u16) -> Option<u8> {
    if unit < 0x80 { Some(unit.to_le_bytes()[0]) } else { None }
}

/// "#" の後の十進の数字の番号。
///
/// # 契約
/// - 拒む: 空、十進の数字でない文字、16 ビットを超える数なら `None`
/// - 後: 十進の数の番号 @test(sake::guests findres::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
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

/// 言語ごとの在りかのうち、ただ一つのもの。
///
/// # 契約
/// - 拒む: 複数の言語なら `End`
/// - 後: 一つの言語の在りか、無ければ `None` @test(the_rescursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub fn one_language(api: &'static str, languages: &[Data]) -> Result<Option<Data>, End> {
    match languages {
        [] => Ok(None),
        [data] => Ok(Some(*data)),
        _ => Err(unsupported(api, Kernel32Case::MultilingualResource)),
    }
}

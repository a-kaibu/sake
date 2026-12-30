//! 資源の名前の読み方: 名前の引数 (番号か文字列) を資源のディレクトリの鍵にする。FindResource と、その上に載る user32 の
//! LoadCursor・LoadMenu などが同じ読み方をする (guest/findres.golden・guest/findresw.golden・guest/rescursor.golden)。

use kome::ProcessId;
use sake_cpu::exec::MemFault;

use crate::folders::Chars;
use sake::end::End;
use sake::pe::{Data, Key};
use sake::win::api::{At, unsupported};
use sake::win::cases::Kernel32Case;
pub use sake::win::kernel32::images::Hash;
use sake::win::kernel32::images::{Width, caught_key};
use sake::win::kernel32::vm::ended;
use sake::win::{Env, Reply, access_violation};
use sake_kernel32_core::resources::names;

/// ANSI の資源の名前 (FindResourceA・LoadCursorA) の鍵。
///
/// # 契約
/// - 拒む: ASCII でない名前、256 バイトを超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、他は [`ascii_key`] と同じ。読めなければ access violation の答え @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests rescursor::the_default_host_matches_windows)
pub fn key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match caught_key(process, env, api, (Width::Ansi, name), hash)? {
        Ok(key) => Ok(key),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// [`Chars`] の形の資源の名前の鍵。"#" に続く十進の数は番号 (FindResource と同じ)。
///
/// # 契約
/// - 拒む: [`key_of`] の拒む名前と、読めない番地
/// - 後: 鍵 @test(sake::guests d3dxtexres::the_default_host_matches_windows)
pub fn readable_key(process: ProcessId, env: &mut Env<'_>, api: &'static str, (chars, name): (Chars, u32)) -> Result<Key, End> {
    let width = match chars {
        Chars::Ansi => Width::Ansi,
        Chars::Wide => Width::Wide,
    };
    caught_key(process, env, api, (width, name), Hash::Number)?.map_err(|MemFault { .. }| unsupported(api, Kernel32Case::UnreadableResourceName))
}

/// ASCII の資源の名前 `text` の鍵。
///
/// # 契約
/// - 前: `text` は ASCII
/// - 拒む: `Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: `Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前 @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
pub fn ascii_key(api: &'static str, text: &[u8], hash: Hash) -> Result<Key, End> {
    names::ascii_key(text, hash).map_err(|halt| ended(api, halt))
}

/// UTF-16 の資源の名前 (FindResourceW) の鍵 ([`key_of`] の UTF-16 の形)。
///
/// # 契約
/// - 拒む: ASCII でない名前、255 語を超える名前、`Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: HIWORD が 0 なら番号、他は [`ascii_key`] と同じ。読めなければ access violation の答え @test(sake::guests findresw::the_default_host_matches_windows)
pub fn wide_key_of(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32, hash: Hash) -> Result<Result<Key, Reply>, End> {
    Ok(match caught_key(process, env, api, (Width::Wide, name), hash)? {
        Ok(key) => Ok(key),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// 言語ごとの在りかのうち、ただ一つのもの。
///
/// # 契約
/// - 拒む: 複数の言語なら `End`
/// - 後: 一つの言語の在りか、無ければ `None` @test(sake::translated guest::rescursor::the_translated_run_matches_windows)
pub fn one_language(api: &'static str, languages: &[Data]) -> Result<Option<Data>, End> {
    match languages {
        [] => Ok(None),
        [data] => Ok(Some(*data)),
        _ => Err(unsupported(api, Kernel32Case::MultilingualResource)),
    }
}

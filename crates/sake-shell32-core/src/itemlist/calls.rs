//! 特別なフォルダーの ITEMIDLIST を扱う関数 (`SHGetFolderLocation`・`SHGetSpecialFolderLocation`・`SHGetPathFromIDListA`・`W`・
//! `ILFree`) の処理。項目の形は [`super`]。
//!
//! Windows 実機 (guest/shfolder.golden・guest/shpaths.golden・guest/shlocs.golden) で測った:
//! - ITEMIDLIST を求めると IMalloc で返せるブロックに置いて S_OK。最後のエラーはフォルダーごとの初めての問い合わせが 0、以後は
//!   ERROR_NO_TOKEN で、CSIDL_FLAG_CREATE なら ERROR_ALREADY_EXISTS。二つの関数は同じ覚えを使う。道筋の関数の組
//!   ([`Lookups`](crate::folders::Lookups)) も覚えさせる。知らない番号は出力を NULL にして E_INVALIDARG、最後のエラーは変えない。
//! - SHGetPathFromIDList は道筋を書いて TRUE、最後のエラーを 0 にする。道筋の無い一覧 (ドライブ) は空の文字列を書いて FALSE。
//!   NULL の ITEMIDLIST は入れ物の先頭を 0 にして FALSE、最後のエラーは変えない。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Csidl, Flags, Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::{Located, Shown, append_item, encode, first_located, item_at, items, split_csidl};
use crate::cases::Shell32Case;
use crate::folders::flags::location_creates;
use crate::folders::standing::{Place, place};
use crate::folders::{Asked, Folder};
use crate::shell::{Shell, ensure, give, guest, refused};

/// S_OK。
const S_OK: u32 = 0;
/// CSIDL_DESKTOP。
const DESKTOP: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 読む項目の数の上限 (sake の項目は多くても 10 個)。
const MOST_ITEMS: usize = 16;
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 道筋のあるフォルダー `folder` の ITEMIDLIST の形。`documents` は文書のフォルダーの道筋。
fn listed(folder: Folder, documents: &str, word: Word) -> Shown<'_> {
    if folder == Folder::Documents { Shown::Whole(documents) } else { Shown::Under(folder.listed(word)) }
}

/// 番号 `csidl` (旗を含む) のフォルダーの ITEMIDLIST を `out` に置いて HRESULT を返す。
///
/// # 契約
/// - 拒む: [`location_creates`] の拒む旗、測っていない番号、取れないヒープ、書けない出力先
/// - 後: 知らない番号は `out` に NULL を書いて E_INVALIDARG。他は ITEMIDLIST を置き、最後のエラーは
///   [`Located::error`] @test(sake::guests shpaths::the_default_host_matches_windows) @test(sake::guests shlocs::the_default_host_matches_windows) @test(sake::guests shfolder::the_default_host_matches_windows)
fn locate(state: &mut dyn Shell, csidl: Csidl, out: WordOut) -> Result<Answer, Halt> {
    let (number, flags) = split_csidl(csidl.0);
    let Some(create) = location_creates(flags) else {
        return Err(refused(Shell32Case::FolderFlags));
    };
    let word = state.word();
    let documents = Folder::Documents.path(word);
    // 道筋の無いフォルダーは作る指定を見ない (guest/knownfolders.golden)。ネットワークは測っていないので、作る指定を見る。
    let (shown, folder, network, heeds) = match place(number) {
        Some(Place::Folder(folder)) => (listed(folder, &documents, word), Some(folder), false, true),
        Some(Place::Network) => (Shown::Network, None, true, true),
        Some(Place::Virtual(count)) => (Shown::Virtual(count), None, false, false),
        Some(Place::Drives) => (Shown::Computer, None, false, false),
        Some(Place::Unknown) => {
            refuse_fault(guest(state).write(out.at(), &out.encoded(0)), Shell32Case::UnwritableOut)?;
            return Ok(Answer::new(E_INVALIDARG));
        }
        None => return Err(refused(Shell32Case::UnmeasuredFolder)),
    };
    let desktop = number == DESKTOP;
    let shown = if desktop { Shown::Root } else { shown };
    let bytes = encode(&items(shown)).ok_or_else(|| refused(Shell32Case::HeapExhausted))?;
    give(state, &bytes, out)?;
    let creating = create && heeds;
    if let Some(folder) = folder {
        ensure(state, folder.parts(word))?;
    }
    let known = state.known();
    if let Some(folder) = folder {
        known.lookups.after(folder, if creating { Asked::Create } else { Asked::Current });
    }
    known.namespace.load();
    known.lookups.listed();
    let first = first_located(&mut known.located, number);
    Ok(Answer::fail(Located { creating, first, network, desktop }.error(word), S_OK))
}

/// `SHGetSpecialFolderLocation(持ち主, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: [`locate`] の拒むもの
/// - 後: 出力先が NULL なら E_INVALIDARG (最後のエラーは変えない)。他は [`locate`] @test(sake::guests shfolder::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn sh_get_special_folder_location(state: &mut dyn Shell, (_, folder, out): (Hwnd, Csidl, WordOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    locate(state, folder, out)
}

/// `SHGetFolderLocation(持ち主, CSIDL と旗, トークン, 予約, 出力先)`。
///
/// # 契約
/// - 拒む: NULL でないトークン、2 を超える予約の値、NULL の出力先、[`locate`] の拒むもの
/// - 後: [`locate`] (予約の値は見ない、guest/shpaths.golden) @test(the_two_ways_locate_the_same) @test(sake::guests shpaths::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn sh_get_folder_location(state: &mut dyn Shell, (_, folder, token, reserved, out): (Hwnd, Csidl, Handle, Flags, WordOut)) -> Result<Answer, Halt> {
    if token.0 != 0 {
        return Err(refused(Shell32Case::FolderToken));
    }
    if reserved.0 > 2 || out.at().get() == 0 {
        return Err(refused(Shell32Case::FolderFlags));
    }
    locate(state, folder, out)
}

/// ITEMIDLIST `list` の道筋。
///
/// # 契約
/// - 拒む: 読めない ITEMIDLIST、多すぎる項目、[`append_item`] の拒む項目 (sake が作っていない ITEMIDLIST)
/// - 後: 項目を順に道筋にしたもの。項目が無ければ利用者のデスクトップの道筋 @test(sake::guests knownfolders::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn path_of(state: &mut dyn Shell, list: Va) -> Result<Vec<u8>, Halt> {
    let mut path = Vec::new();
    let mut at = list;
    for index in 0..MOST_ITEMS {
        let size = u16::from_le_bytes(refuse_fault(guest(state).read::<2>(at), Shell32Case::UnreadableItemList)?);
        if size == 0 {
            return Ok(if index == 0 { Folder::Desktop.path(state.word()).into_bytes() } else { path });
        }
        let item = item_at(at.get(), size);
        let body = refuse_fault(guest(state).read_vec(Va::new(item.body), item.len), Shell32Case::UnreadableItemList)?;
        append_item(&mut path, &body).ok_or_else(|| refused(Shell32Case::ForeignItemList))?;
        at = Va::new(item.next);
    }
    Err(refused(Shell32Case::ForeignItemList))
}

/// 道筋のバイト `path` と終わりの 0 の、`chars` の形のバイト列 (sake の道筋は ASCII の字だけなので、各バイトがそのまま UTF-16 の
/// 単位になる)。
///
/// # 契約
/// - 後: バイトごとに一つの字と、終わりの 0 @test(a_located_folder_reads_back_and_is_freed)
fn text(path: &[u8], chars: Encoding) -> Vec<u8> {
    let mut bytes = Vec::new();
    for &byte in path.iter().chain(&[0]) {
        bytes.push(byte);
        if chars == Encoding::Wide {
            bytes.push(0);
        }
    }
    bytes
}

/// `SHGetPathFromIDList(ITEMIDLIST, 入れ物)` の A か W。
///
/// # 契約
/// - 拒む: [`path_of`] の拒むものと書けない入れ物
/// - 後: NULL の ITEMIDLIST は入れ物の先頭に 0 を書いて FALSE、最後のエラーは変えない。他は道筋と終わりの 0 を書いて最後のエラーを 0 に
///   し、道筋があれば TRUE、無ければ FALSE @test(sake::guests shfolder::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn path_from(state: &mut dyn Shell, chars: Encoding, (list, buffer): (Va, Va)) -> Result<Answer, Halt> {
    let path = if list.get() == 0 { Vec::new() } else { path_of(state, list)? };
    refuse_fault(guest(state).write(buffer, &text(&path, chars)), Shell32Case::UnwritableBuffer)?;
    Ok(match (list.get(), path.is_empty()) {
        (0, _) => Answer::new(FALSE),
        (_, true) => Answer::fail(WinError::SUCCESS, FALSE),
        (_, false) => Answer::fail(WinError::SUCCESS, TRUE),
    })
}

/// `SHGetPathFromIDListA(ITEMIDLIST, 入れ物)`。
///
/// # Errors
/// [`path_from`] の拒むもの。
pub fn sh_get_path_from_id_list_a(state: &mut dyn Shell, args: (Va, Va)) -> Result<Answer, Halt> {
    path_from(state, Encoding::Ansi, args)
}

/// `SHGetPathFromIDListW(ITEMIDLIST, 入れ物)`。
///
/// # Errors
/// [`path_from`] の拒むもの。
pub fn sh_get_path_from_id_list_w(state: &mut dyn Shell, args: (Va, Va)) -> Result<Answer, Halt> {
    path_from(state, Encoding::Wide, args)
}

/// `ILFree(ITEMIDLIST)`。
///
/// # 契約
/// - 拒む: NULL でもブロックでもない番地 (Windows で測っていない)
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests shpaths::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn il_free(state: &mut dyn Shell, (block,): (Va,)) -> Result<Answer, Halt> {
    if block.get() != 0 && !state.heap().give(block.get())? {
        return Err(refused(Shell32Case::ForeignItemList));
    }
    Ok(Answer::new(0))
}

//! 特別なフォルダーの ITEMIDLIST (shell32 の `SHGetFolderLocation`・`SHGetSpecialFolderLocation`・`SHGetPathFromIDListA`・`W`・`ILFree`)。
//!
//! Windows 実機 (guest/shfolder.golden・guest/shpaths.golden・guest/shlocs.golden) で測った:
//! - ITEMIDLIST を求めると IMalloc で返せるブロックに置いて S_OK。最後のエラーはフォルダーごとの初めての問い合わせが 0、以後は
//!   ERROR_NO_TOKEN で、CSIDL_FLAG_CREATE なら ERROR_ALREADY_EXISTS。二つの関数は同じ覚えを使う。道筋の関数の組
//!   ([`sake_shell32_core::folders::Lookups`]) も覚えさせる。知らない番号は出力を NULL にして E_INVALIDARG、最後のエラーは変えない。
//! - SHGetPathFromIDList は道筋を書いて TRUE、最後のエラーを 0 にする。道筋の無い一覧 (ドライブ) は空の文字列を書いて FALSE。
//!   NULL の ITEMIDLIST は入れ物の先頭を 0 にして FALSE、最後のエラーは変えない。
//!
//! 項目の形は [`sake_shell32_core::itemlist`]。

use sake::win::word::Word;
use sake::win::portable::WordOut;
use sake::win::args::Hwnd;
use sake::win::args::{Csidl, Flags};
use crate::shell32::cases::Shell32Case;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::handles::Handle as KernelHandle;
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake_shell32_core::itemlist::{item_at, Shown, append_item, encode, first_located, items, split_csidl, Located};
use crate::shell32::{Shell32, needs};
use crate::shell32::folder::{CREATE, DRIVES, NETWORK, UNKNOWN_NUMBERS};
use sake_shell32_core::folders::{Asked, Folder};

/// ITEMIDLIST の関数。
pub static APIS: [Api; 5] = [
    api!(Shell32, "SHGetSpecialFolderLocation", portable sh_get_special_folder_location, loads FolderList),
    api!(Shell32, "SHGetFolderLocation", portable sh_get_folder_location, loads FolderList),
    api!(Shell32, "SHGetPathFromIDListA", portable sh_get_path_from_id_list_a),
    api!(Shell32, "SHGetPathFromIDListW", portable sh_get_path_from_id_list_w),
    api!(Shell32, "ILFree", portable il_free),
];

/// デスクトップの根の番号 (CSIDL_DESKTOP)。
const DESKTOP: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 読む項目の数の上限 (sake の項目は多くても 10 個)。
const MOST_ITEMS: usize = 16;

/// `bytes` を CoTaskMemFree で返せる新しいブロックに書き、出力先 `out` に番地を書く。`api` は拒むときの名前。
///
/// # 契約
/// - 拒む: 取れないヒープ、ブロックの大きさにできない `bytes`、書けないブロックか出力先なら `End`
/// - 後: 出力先の番地のブロックが `bytes` を持つ @test(sake::guests shfolder::the_default_host_matches_windows) @test(sake::guests folderw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[u8], WordOut) -> Result<(), End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, bytes: &[u8], out: WordOut) -> Result<(), End> {
    let block = heap_copy(ctx, api, bytes)?;
    abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(block)).or_unsupported(api, Shell32Case::UnwritableOut)
}

/// ヒープの新しいブロックに `bytes` を書いて、その番地を返す。
pub(super) fn heap_copy(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, bytes: &[u8]) -> Result<u32, End> {
    let len = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Shell32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(len)?.ok_or(unsupported(api, Shell32Case::HeapExhausted))?;
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), bytes).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    Ok(block)
}

/// 番号 `number` (`folder` はその道筋のあるフォルダー) の ITEMIDLIST の形。`documents` は文書のフォルダーの道筋。
fn shown_of(number: u32, folder: Option<Folder>, documents: &str, word: Word) -> Shown<'_> {
    if number == DESKTOP {
        return Shown::Root;
    }
    let Some(folder) = folder else {
        return match Folder::virtual_items(number) {
            Some(count) => Shown::Virtual(count),
            None if number == NETWORK => Shown::Network,
            None => Shown::Computer,
        };
    };
    if folder == Folder::Documents { Shown::Whole(documents) } else { Shown::Under(folder.listed(word)) }
}

/// 番号 `csidl` (旗を含む) のフォルダーの ITEMIDLIST を `out` に置いて HRESULT を返す。
///
/// # 契約
/// - 拒む: CSIDL_FLAG_CREATE の他の旗、測っていない番号、取れないヒープ、書けない出力先は `End`
/// - 後: 知らない番号は `out` に NULL を書いて E_INVALIDARG。他は ITEMIDLIST を置き、最後のエラーは作る指定なら ERROR_ALREADY_EXISTS、
///   [`Located::error`] @test(sake::guests shpaths::the_default_host_matches_windows) @test(sake::guests shlocs::the_default_host_matches_windows) @test(sake::guests shfolder::the_default_host_matches_windows)
fn locate(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, csidl: u32, out: WordOut) -> Result<Reply, End> {
    let (number, flags) = split_csidl(csidl);
    if flags & !CREATE != 0 {
        return Err(unsupported(api, Shell32Case::FolderFlags));
    }
    let folder = Folder::of_csidl(number);
    if folder.is_none() && number != DRIVES && number != NETWORK && Folder::virtual_items(number).is_none() {
        if !UNKNOWN_NUMBERS.contains(&number) {
            return Err(unsupported(api, Shell32Case::UnmeasuredFolder));
        }
        abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(0)).or_unsupported(api, Shell32Case::UnwritableOut)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let word = needs::word(ctx);
    let documents = Folder::Documents.path(word);
    let shown = shown_of(number, folder, &documents, word);
    let bytes = encode(&items(shown)).ok_or(unsupported(api, Shell32Case::HeapExhausted))?;
    give(ctx, api, &bytes, out)?;
    ctx.dll_mut().namespace.load();
    let first = first_located(&mut ctx.dll_mut().located, number);
    // 道筋の無いフォルダーは作る指定を見ない (guest/knownfolders.golden)。ネットワークは測っていないので、作る指定を見る。
    let creating = flags == CREATE && (folder.is_some() || number == NETWORK);
    if let Some(folder) = folder {
        needs::present(ctx, folder.parts(word))?;
        ctx.dll_mut().lookups.after(folder, if creating { Asked::Create } else { Asked::Current });
    }
    ctx.dll_mut().lookups.listed();
    ctx.set_last_error(Located { creating, first, network: number == NETWORK, desktop: number == DESKTOP }.error(word))?;
    Ok(Reply::Return(0))
}

/// `SHGetSpecialFolderLocation(持ち主, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: [`locate`] の拒むもの
/// - 後: 出力先が NULL なら E_INVALIDARG (最後のエラーは変えない)。他は [`locate`] @test(sake::guests shfolder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, WordOut)) -> Result<Reply, End>)]
fn sh_get_special_folder_location(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, folder, out): (Hwnd, Csidl, WordOut)) -> Result<Reply, End> {
    if out.at().get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    locate(ctx, "SHGetSpecialFolderLocation", folder.0, out)
}

/// `SHGetFolderLocation(持ち主, CSIDL と旗, トークン, 予約, 出力先)`。
///
/// # 契約
/// - 拒む: NULL でないトークン、0 と 1 の他の予約の値、NULL の出力先、[`locate`] の拒むもの
/// - 後: [`locate`] (予約の値は見ない、guest/shpaths.golden) @test(sake::guests shpaths::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, WordOut)) -> Result<Reply, End>)]
fn sh_get_folder_location(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, folder, token, reserved, out): (Hwnd, Csidl, KernelHandle, Flags, WordOut)) -> Result<Reply, End> {
    const API: &str = "SHGetFolderLocation";
    if token.0 != 0 {
        return Err(unsupported(API, Shell32Case::FolderToken));
    }
    if reserved.0 > 1 || out.at().get() == 0 {
        return Err(unsupported(API, Shell32Case::FolderFlags));
    }
    locate(ctx, API, folder.0, out)
}

/// ITEMIDLIST `list` の項目の中身。
///
/// # 契約
/// - 拒む: 読めない ITEMIDLIST と多すぎる項目 (sake が作っていない ITEMIDLIST) は `End`
/// - 後: 大きさの欄を除いた中身を順に @test(sake::guests shpaths::the_default_host_matches_windows)
fn bodies(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, list: Va) -> Result<Vec<Vec<u8>>, End> {
    let mut bodies = Vec::new();
    let mut at = list;
    for _ in 0..MOST_ITEMS {
        let head = abi::read_vec(ctx.process(), ctx.env(), at, 2).or_unsupported(api, Shell32Case::UnreadableItemList)?;
        let (Some(&low), Some(&high)) = (head.first(), head.get(1)) else { return Err(unsupported(api, Shell32Case::UnreadableItemList)) };
        let size = u16::from_le_bytes([low, high]);
        if size == 0 {
            return Ok(bodies);
        }
        let item = item_at(at.get(), size);
        bodies.push(abi::read_vec(ctx.process(), ctx.env(), Va::new(item.body), item.len).or_unsupported(api, Shell32Case::UnreadableItemList)?);
        at = Va::new(item.next);
    }
    Err(unsupported(api, Shell32Case::ForeignItemList))
}

/// ITEMIDLIST `list` の道筋。
///
/// # 契約
/// - 拒む: [`bodies`] の拒むものと、[`append_item`] の拒む項目は `End`
/// - 後: 項目を順に道筋にしたもの。項目が無ければ利用者のデスクトップの道筋 @test(sake::guests knownfolders::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn path_of(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, list: Va) -> Result<Vec<u8>, End> {
    let mut path = Vec::new();
    let bodies = bodies(ctx, api, list)?;
    if bodies.is_empty() {
        return Ok(Folder::Desktop.path(needs::word(ctx)).into_bytes());
    }
    for body in bodies {
        append_item(&mut path, &body).ok_or(unsupported(api, Shell32Case::ForeignItemList))?;
    }
    Ok(path)
}

/// `SHGetPathFromIDList(ITEMIDLIST, 入れ物)` の A か W。`unit` は道筋のバイトを入れ物の文字にする。
///
/// # 契約
/// - 拒む: [`path_of`] の拒むものと書けない入れ物は `End`
/// - 後: NULL の ITEMIDLIST は入れ物の先頭に 0 を書いて FALSE、最後のエラーは変えない。他は道筋と終わりの 0 を書いて最後のエラーを 0 に
///   し、道筋があれば TRUE、無ければ FALSE @test(sake::guests shfolder::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn path_from(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, (list, buffer): (Va, Va), unit: fn(&[u8]) -> Vec<u8>) -> Result<Reply, End> {
    if list.get() == 0 {
        abi::write_bytes(ctx.process(), ctx.env(), buffer, &unit(&[0])).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
        return Ok(Reply::Return(FALSE));
    }
    let mut path = path_of(ctx, api, list)?;
    let found = !path.is_empty();
    path.push(0);
    abi::write_bytes(ctx.process(), ctx.env(), buffer, &unit(&path)).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(if found { TRUE } else { FALSE }))
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Va)) -> Result<Reply, End>)]
fn sh_get_path_from_id_list_a(ctx: &mut Ctx<'_, '_, Shell32>, args: (Va, Va)) -> Result<Reply, End> {
    path_from(ctx, "SHGetPathFromIDListA", args, <[u8]>::to_vec)
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Va)) -> Result<Reply, End>)]
fn sh_get_path_from_id_list_w(ctx: &mut Ctx<'_, '_, Shell32>, args: (Va, Va)) -> Result<Reply, End> {
    // sake の道筋は ASCII の字だけなので、各バイトがそのまま UTF-16 の単位になる。
    path_from(ctx, "SHGetPathFromIDListW", args, |path| path.iter().flat_map(|&byte| u16::from(byte).to_le_bytes()).collect())
}

/// `ILFree(ITEMIDLIST)`。
///
/// # 契約
/// - 拒む: NULL でもブロックでもない番地 (Windows で測っていない) は `End`
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests shpaths::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va,)) -> Result<Reply, End>)]
fn il_free(ctx: &mut Ctx<'_, '_, Shell32>, (block,): (Va,)) -> Result<Reply, End> {
    if block.get() != 0 && !ctx.heap_free(block.get()) {
        return Err(unsupported("ILFree", Shell32Case::ForeignItemList));
    }
    Ok(Reply::Return(0))
}

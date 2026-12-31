//! 特別なフォルダーの表と、UTF-16 の道筋を返す関数 (shell32 の `SHGetKnownFolderPath`・`SHGetFolderPathW`)。
//!
//! Windows 実機 (guest/folderw.golden) で測った。
//! - 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
//! - 成功した後の最後のエラーは [`sake_shell32_core::folders::Lookups::after`] (guest/oncefolder*.golden)。フォルダーの組ごとに、プロセスの初めの問い合わせ
//!   だけが 0 で、以後は ERROR_NO_TOKEN になる。
//! - 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。知らない CSIDL は
//!   E_INVALIDARG で、入れ物にも最後のエラーにも触れない。道筋の無い CSIDL_DRIVES と仮想の
//!   フォルダーは E_FAIL と最後のエラー 0 (guest/shdir.golden・guest/knownfolders.golden)。
//! - どの問い合わせがどの組を覚えさせるかは、全ての組を新しいプロセスで測った (guest/oncepairs.golden・guest/oncemarks.golden)。

use sake::win::word::Word;
use sake::win::portable::WordOut;
use sake::win::handles::Handle as KernelHandle;
use sake::win::args::Hwnd;
use sake::win::args::{Csidl, Flags};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::shell32::{Shell32, needs};
use sake_shell32_core::folders::{Asked, Folder, Told};
use sake_shell32_core::itemlist::split_csidl;

/// 特別なフォルダーの関数。
pub static APIS: [Api; 3] = [
    api!(Shell32, "SHGetFolderPathA", portable sh_get_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetKnownFolderPath", portable sh_get_known_folder_path, loads FolderPath),
    api!(Shell32, "SHGetFolderPathW", portable sh_get_folder_path_w, loads FolderPath),
];

/// 知らない CSIDL の答え。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 知らない GUID の答え (HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND))。
const NOT_FOUND: u32 = 0x8007_0002;
/// CSIDL_FLAG_CREATE と KF_FLAG_CREATE。
pub(super) const CREATE: u32 = 0x8000;
/// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
const TYPE_DEFAULT: u32 = 1;
/// 測った道筋の種類の最も大きい値 (SHGFP_TYPE_CURRENT は 0、2 は 0 と同じ)。
const TYPE_MOST: u32 = 2;
/// Windows に無い、測った CSIDL の番号。
pub(super) const UNKNOWN_NUMBERS: [u32; 2] = [0x3F, 0x7F];
/// 道筋の無いフォルダー (CSIDL_DRIVES)。
pub(super) const DRIVES: u32 = 0x11;
/// 道筋の無いフォルダー (CSIDL_NETWORK)。
pub(super) const NETWORK: u32 = 0x12;
/// 道筋の無いフォルダーの答え (E_FAIL)。
const E_FAIL: u32 = 0x8000_4005;
/// Windows に無い、測った GUID。
const UNKNOWN_ID: [u32; 4] = [1, 2, 3, 4];
/// 成功 (S_OK)。
const S_OK: u32 = 0;

/// [`sake_shell32_core::folders::Lookups::after`] の答えの Win32 のエラー。
#[flux_rs::spec(fn(Told) -> WinError)]
pub(super) const fn told(told: Told) -> WinError {
    match told {
        Told::Success => WinError::SUCCESS,
        Told::AlreadyExists => WinError::ALREADY_EXISTS,
        Told::NoToken => WinError::NO_TOKEN,
    }
}

/// フォルダー `folder` を `asked` で尋ねた後の始末: 記憶域にフォルダーがあるようにして、最後のエラーを決める。
///
/// # 契約
/// - 拒む: フォルダーを作れない記憶域は `End`
/// - 後: 記憶域にフォルダーがあり、最後のエラーは [`sake_shell32_core::folders::Lookups::after`] @test(sake::guests folderw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Folder, Asked) -> Result<(), End>)]
pub(super) fn found(ctx: &mut Ctx<'_, '_, Shell32>, folder: Folder, asked: Asked) -> Result<(), End> {
    needs::present(ctx, folder.parts(needs::word(ctx)))?;
    let error = told(ctx.dll_mut().lookups.after(folder, asked));
    ctx.set_last_error(error)
}

/// 道筋 `path` の、終わりの 0 を付けた UTF-16 のバイト列。
///
/// # 契約
/// - 後: `path` の UTF-16 (リトルエンディアン) と終わりの 0 @test(sake::guests folderw::the_default_host_matches_windows)
fn wide(path: &str) -> Vec<u8> {
    path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `SHGetKnownFolderPath(GUID, 旗, トークン, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない GUID、KF_FLAG_CREATE の他の旗、NULL でないトークン、読めない GUID、書けない出力先、取れないヒープは `End`
/// - 後: 道筋を CoTaskMemFree で返せるブロックに書いて出力先に番地を書き、S_OK。知らない GUID は出力先に NULL を書いて [`NOT_FOUND`]、最後のエラーは 0 @test(sake::guests folderw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Flags, KernelHandle, WordOut)) -> Result<Reply, End>)]
fn sh_get_known_folder_path(ctx: &mut Ctx<'_, '_, Shell32>, (id, flags, token, out): (Va, Flags, KernelHandle, WordOut)) -> Result<Reply, End> {
    const API: &str = "SHGetKnownFolderPath";
    if token.0 != 0 {
        return Err(unsupported(API, Shell32Case::FolderToken));
    }
    if flags.0 & !CREATE != 0 {
        return Err(unsupported(API, Shell32Case::FolderFlags));
    }
    let id = abi::read_value::<[u32; 4]>(ctx.process(), ctx.env(), id).or_unsupported(API, Shell32Case::UnreadableFolderId)?;
    let Some(folder) = Folder::of_id(id) else {
        if id != UNKNOWN_ID {
            return Err(unsupported(API, Shell32Case::UnmeasuredFolder));
        }
        abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(0)).or_unsupported(API, Shell32Case::UnwritableOut)?;
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(NOT_FOUND));
    };
    super::itemlist::give(ctx, API, &wide(&folder.path(needs::word(ctx))), out)?;
    found(ctx, folder, if flags.0 == CREATE { Asked::Create } else { Asked::Current })?;
    Ok(Reply::Return(S_OK))
}

/// `SHGetFolderPath(持ち主, CSIDL と旗, トークン, 道筋の種類, 入れ物)` の A か W。`bytes` はフォルダーの道筋の、終わりの 0 を付けた
/// 入れ物の中身。
///
/// # 契約
/// - 拒む: 測っていない番号、CSIDL_FLAG_CREATE の他の旗、2 を超える道筋の種類、NULL でないトークン、書けない入れ物は `End`
/// - 後: 道筋と終わりの 0 を入れ物に書いて S_OK。CSIDL_DRIVES と仮想のフォルダー ([`Folder::virtual_items`]) は E_FAIL と最後のエラー 0、知らない番号は E_INVALIDARG で、どちらも入れ物に触れない (知らない番号は最後のエラーにも) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests shdir::the_default_host_matches_windows)
fn folder_path(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, (_owner, csidl, token, kind, path): FolderPathArgs, bytes: fn(&str) -> Vec<u8>) -> Result<Reply, End> {
    if token.0 != 0 {
        return Err(unsupported(api, Shell32Case::FolderToken));
    }
    let (number, flags) = split_csidl(csidl.0);
    if flags & !CREATE != 0 || kind.0 > TYPE_MOST {
        return Err(unsupported(api, Shell32Case::FolderFlags));
    }
    let Some(folder) = Folder::of_csidl(number) else {
        return match csidl.0 {
            _ if number == DRIVES || Folder::virtual_items(number).is_some() => ctx.fail(WinError::SUCCESS, E_FAIL),
            _ if UNKNOWN_NUMBERS.contains(&number) => Ok(Reply::Return(E_INVALIDARG)),
            _ => Err(unsupported(api, Shell32Case::UnmeasuredFolder)),
        };
    };
    let word = needs::word(ctx);
    let shown = if kind.0 == TYPE_DEFAULT { folder.default_path(word) } else { folder.path(word) };
    let written = bytes(&shown);
    abi::write_bytes(ctx.process(), ctx.env(), path, &written).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    let asked = if flags == CREATE { Asked::Create } else if kind.0 == TYPE_DEFAULT { Asked::Default } else { Asked::Current };
    found(ctx, folder, asked)?;
    Ok(Reply::Return(S_OK))
}

/// `SHGetFolderPath` の引数。
type FolderPathArgs = (Hwnd, Csidl, KernelHandle, Flags, Va);

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End>)]
fn sh_get_folder_path_w(ctx: &mut Ctx<'_, '_, Shell32>, args: FolderPathArgs) -> Result<Reply, End> {
    folder_path(ctx, "SHGetFolderPathW", args, wide)
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Csidl, KernelHandle, Flags, Va)) -> Result<Reply, End>)]
fn sh_get_folder_path_a(ctx: &mut Ctx<'_, '_, Shell32>, args: FolderPathArgs) -> Result<Reply, End> {
    folder_path(ctx, "SHGetFolderPathA", args, |path| path.bytes().chain([0]).collect())
}

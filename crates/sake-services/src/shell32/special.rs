//! 特別なフォルダー (shell32 の `SHGetSpecialFolderPathA`・`W`) と `IsUserAnAdmin`。道筋の表は [`super::folder`]。
//!
//! Windows 実機 (guest/krkrpaths.golden・guest/shpaths.golden) で測った: 道筋を書いて TRUE。ドライブの一覧 (道筋が無い) は FALSE と
//! 最後のエラー 0、知らない番号は FALSE で、どちらも入れ物に触れない (知らない番号は最後のエラーにも)。fCreate と CSIDL_FLAG_CREATE は
//! 作る指定。成功した後の最後のエラーは [`super::folder`] の規則。IsUserAnAdmin は昇格していれば TRUE で、最後のエラーを変えない。

use sake::win::word::Word;
use sake::win::args::Hwnd;
use sake::win::args::{Bool32, Csidl};
use crate::shell32::cases::Shell32Case;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_shell32_core::itemlist::split_csidl;
use crate::shell32::Shell32;
use crate::shell32::folder::{CREATE, DRIVES, UNKNOWN_NUMBERS};
use sake_shell32_core::folders::{Asked, Folder};
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;

/// 特別なフォルダーの関数。
pub static APIS: [Api; 3] = [
    api!(Shell32, "IsUserAnAdmin", portable is_user_an_admin),
    api!(Shell32, "SHGetSpecialFolderPathA", portable sh_get_special_folder_path_a, loads FolderPath),
    api!(Shell32, "SHGetSpecialFolderPathW", portable sh_get_special_folder_path_w, loads FolderPath),
];

/// `SHGetSpecialFolderPath(持ち主, 入れ物, CSIDL, fCreate)` の引数。
type Arguments = (Hwnd, Va, Csidl, Bool32);

/// `bytes` はフォルダーの道筋の、終わりの 0 を付けた入れ物の中身。
///
/// # 契約
/// - 拒む: CSIDL_FLAG_CREATE の他の旗、測っていない番号、書けない入れ物は `Unsupported`
/// - 後: 道筋と終わりの 0 を書いて TRUE、最後のエラーは [`super::folder::found`] の決めるもの。道筋の無い番号と知らない番号は FALSE @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn special_path(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, (_owner, path, folder, create): Arguments, bytes: fn(Folder, Word) -> Vec<u8>) -> Result<Reply, End> {
    let (number, flags) = split_csidl(folder.0);
    if flags & !CREATE != 0 {
        return Err(unsupported(api, Shell32Case::FolderFlags));
    }
    let Some(folder) = Folder::of_csidl(number) else {
        return match number {
            DRIVES => ctx.fail(WinError::SUCCESS, FALSE),
            _ if UNKNOWN_NUMBERS.contains(&number) => Ok(Reply::Return(FALSE)),
            _ => Err(unsupported(api, Shell32Case::UnmeasuredFolder)),
        };
    };
    let written = bytes(folder, super::needs::word(ctx));
    abi::write_bytes(ctx.process(), ctx.env(), path, &written).or_unsupported(api, Shell32Case::UnwritableBuffer)?;
    let asked = if create.0 != 0 || flags == CREATE { Asked::Create } else { Asked::Current };
    super::folder::found(ctx, folder, asked)?;
    Ok(Reply::Return(TRUE))
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Csidl, Bool32)) -> Result<Reply, End>)]
fn sh_get_special_folder_path_a(ctx: &mut Ctx<'_, '_, Shell32>, args: Arguments) -> Result<Reply, End> {
    special_path(ctx, "SHGetSpecialFolderPathA", args, |folder, word| folder.path(word).bytes().chain([0]).collect())
}

#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Csidl, Bool32)) -> Result<Reply, End>)]
fn sh_get_special_folder_path_w(ctx: &mut Ctx<'_, '_, Shell32>, args: Arguments) -> Result<Reply, End> {
    special_path(ctx, "SHGetSpecialFolderPathW", args, |folder, word| folder.path(word).encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())
}

/// `IsUserAnAdmin()`。
///
/// # 契約
/// - 後: 昇格していれば TRUE、他は FALSE。最後のエラーは変えない @test(sake::guests shpaths::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, ()) -> Result<Reply, End>)]
const fn is_user_an_admin(ctx: &mut Ctx<'_, '_, Shell32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(if ctx.core().start.elevated { TRUE } else { FALSE }))
}

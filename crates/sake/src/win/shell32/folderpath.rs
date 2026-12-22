//! 特別なフォルダーの道筋 (shell32 の `SHGetFolderPathW`)。
//!
//! 全て Windows 実機 (guest/shdir.golden、808、32 ビットのプロセス) で測った。
//! - 道筋と終わりの 0 を UTF-16 で書いて S_OK。Windows・プログラムのフォルダーと CSIDL_COMMON_APPDATA は最後のエラーを 0 に、他の
//!   (公開の・利用者ごとの) フォルダーは ERROR_NO_TOKEN にする。
//! - CSIDL_FLAG_CREATE の付いた CSIDL_APPDATA は、フォルダーが既にあるので最後のエラーが ERROR_ALREADY_EXISTS。
//! - 道筋の無いフォルダー (CSIDL_DRIVES) は E_FAIL と最後のエラー 0、知らない番号 0x3F は E_INVALIDARG (最後のエラーは変えない)。
//!   どちらも入れ物に触れない。
//!
//! 利用者の名前は機械ごとなので、[`super::special`] と同じ `sake` とする。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, HostPath, StorageError};
use crate::text::Wtf8;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Shell32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::shell32::Shell32;

/// 特別なフォルダーの道筋の関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetFolderPathW", sh_get_folder_path_w),
];

/// S_OK。
const S_OK: u32 = 0;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// CSIDL_WINDOWS。
const CSIDL_WINDOWS: u32 = 0x24;
/// CSIDL_FLAG_CREATE の付いた CSIDL_APPDATA。
const CREATE_APPDATA: u32 = 0x801A;

/// フォルダーの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Folder {
    /// 道筋 (ドライブ C: の根からの部分) と、書く最後のエラー。
    Path(&'static str, WinError),
    /// CSIDL_FLAG_CREATE の付いた道筋。
    Created(&'static str),
    /// 道筋の無いフォルダー。
    Virtual,
    /// 知らない番号。
    Unknown,
}

/// 番号 `folder` と旗 `flags` (SHGFP_TYPE_*) のフォルダー。
///
/// # 契約
/// - 拒む: 測っていない番号は `UnmeasuredFolder`、CSIDL_WINDOWS の他の 0 でない旗と、CSIDL_WINDOWS の 2 より大きい旗は `UnmeasuredFolderFlags`
/// - 後: 測った答え。CSIDL_WINDOWS の旗 2 だけは最後のエラーが ERROR_NO_TOKEN @test(sake::guests shdir::the_default_host_matches_windows) @kani(shell_folder_answers)
///
/// 篩型で絞らない: 番号と旗はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Folder, Shell32Case>)]
pub(in crate::win) const fn folder_of(folder: u32, flags: u32) -> Result<Folder, Shell32Case> {
    let found = match folder {
        CSIDL_WINDOWS => match flags {
            0 | 1 => return Ok(Folder::Path("Windows", WinError::SUCCESS)),
            2 => return Ok(Folder::Path("Windows", WinError::NO_TOKEN)),
            _ => return Err(Shell32Case::UnmeasuredFolderFlags),
        },
        0x02 => Folder::Path("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs", WinError::NO_TOKEN),
        0x05 => Folder::Path("Users\\sake\\Documents", WinError::NO_TOKEN),
        0x0B => Folder::Path("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu", WinError::NO_TOKEN),
        0x10 => Folder::Path("Users\\sake\\Desktop", WinError::NO_TOKEN),
        0x11 => Folder::Virtual,
        0x14 => Folder::Path("Windows\\Fonts", WinError::SUCCESS),
        0x16 => Folder::Path("ProgramData\\Microsoft\\Windows\\Start Menu", WinError::NO_TOKEN),
        0x17 => Folder::Path("ProgramData\\Microsoft\\Windows\\Start Menu\\Programs", WinError::NO_TOKEN),
        0x18 => Folder::Path("ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Startup", WinError::NO_TOKEN),
        0x19 => Folder::Path("Users\\Public\\Desktop", WinError::NO_TOKEN),
        0x1A => Folder::Path("Users\\sake\\AppData\\Roaming", WinError::NO_TOKEN),
        0x1C => Folder::Path("Users\\sake\\AppData\\Local", WinError::NO_TOKEN),
        0x23 => Folder::Path("ProgramData", WinError::SUCCESS),
        0x25 => Folder::Path("Windows\\system32", WinError::SUCCESS),
        0x26 | 0x2A => Folder::Path("Program Files (x86)", WinError::SUCCESS),
        0x28 => Folder::Path("Users\\sake", WinError::NO_TOKEN),
        0x29 => Folder::Path("Windows\\SysWOW64", WinError::SUCCESS),
        0x2B | 0x2C => Folder::Path("Program Files (x86)\\Common Files", WinError::SUCCESS),
        0x2D => Folder::Path("ProgramData\\Microsoft\\Windows\\Templates", WinError::NO_TOKEN),
        0x2E => Folder::Path("Users\\Public\\Documents", WinError::NO_TOKEN),
        0x3F => Folder::Unknown,
        CREATE_APPDATA => Folder::Created("Users\\sake\\AppData\\Roaming"),
        _ => return Err(Shell32Case::UnmeasuredFolder),
    };
    if flags != 0 {
        return Err(Shell32Case::UnmeasuredFolderFlags);
    }
    Ok(found)
}

/// `SHGetFolderPathW(持ち主, フォルダー, トークン, 旗, 入れ物)`。
///
/// # 契約
/// - 拒む: NULL でないトークン、[`folder_of`] の拒む番号と旗、書けない入れ物は `Unsupported`。CSIDL_FLAG_CREATE のフォルダーを作れない記憶域の失敗は `End`
/// - 後: 道筋があれば `C:\` からの道筋と終わりの 0 を書いて S_OK、最後のエラーはフォルダーごとのもの。CSIDL_FLAG_CREATE なら記憶域に無いフォルダーを作り、ERROR_ALREADY_EXISTS (実機の利用者には常にある)。道筋が無ければ何も書かずに E_FAIL (最後のエラー 0)、知らない番号は E_INVALIDARG (最後のエラーは変えない) @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 道筋を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn sh_get_folder_path_w(ctx: &mut Ctx<'_, '_, Shell32>, (_owner, folder, token, flags, buffer): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SHGetFolderPathW";
    if token != 0 {
        return Err(unsupported(API, Shell32Case::FolderToken));
    }
    let (path, error) = match folder_of(folder, flags).map_err(|case| unsupported(API, case))? {
        Folder::Path(path, error) => (path, error),
        Folder::Created(path) => {
            let host = HostPath::new(path.split('\\').map(Wtf8::from).collect());
            match ctx.env().host.change(&host, Change::CreateTree) {
                Ok(()) | Err(StorageError::AlreadyExists) => {}
                Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
            }
            (path, WinError::ALREADY_EXISTS)
        }
        Folder::Virtual => return ctx.fail(WinError::SUCCESS, E_FAIL),
        Folder::Unknown => return Ok(Reply::Return(E_INVALIDARG)),
    };
    let bytes: Vec<u8> = "C:\\".encode_utf16().chain(path.encode_utf16()).chain([0]).flat_map(u16::to_le_bytes).collect();
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(buffer), &bytes).or_unsupported(API, Shell32Case::UnwritableBuffer)?;
    ctx.set_last_error(error)?;
    Ok(Reply::Return(S_OK))
}

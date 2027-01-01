//! 特別なフォルダーの道筋を返す関数 (`SHGetKnownFolderPath`・`SHGetFolderPathA`・`W`・`SHGetSpecialFolderPathA`・`W`) と
//! `IsUserAnAdmin`。
//!
//! Windows 実機 (guest/folderw.golden・guest/krkrpaths.golden・guest/shpaths.golden) で測った。
//! - 利用者のフォルダーは `C:\Users\<利用者>\…`。利用者の名前は機械ごとなので、sake の利用者は `sake` とする。
//! - 成功した後の最後のエラーは [`Lookups::after`](super::Lookups::after) (guest/oncefolder*.golden)。
//! - 知らない GUID は ERROR_FILE_NOT_FOUND の HRESULT で、道筋に NULL を書いて最後のエラーを 0 にする。
//! - 知らない CSIDL は、入れ物にも最後のエラーにも触れない。答えは SHGetFolderPath が E_INVALIDARG、SHGetSpecialFolderPath が
//!   FALSE。道筋の無い CSIDL は最後のエラーを 0 にして、E_FAIL か FALSE (guest/shdir.golden・guest/knownfolders.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Bool32, Csidl, Flags, Handle, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::flags::{known_asked, path_creates};
use super::standing::{Place, place};
use super::{Asked, Folder};
use crate::cases::Shell32Case;
use crate::itemlist::split_csidl;
use crate::shell::{Shell, ensure, give, guest, refused};

/// S_OK。
const S_OK: u32 = 0;
/// 知らない CSIDL の答え。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 知らない GUID の答え (HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND))。
const NOT_FOUND: u32 = 0x8007_0002;
/// 道筋の無いフォルダーの答え (E_FAIL)。
const E_FAIL: u32 = 0x8000_4005;
/// 既定の道筋 (SHGFP_TYPE_DEFAULT)。
const TYPE_DEFAULT: u32 = 1;
/// 測った道筋の種類の最も大きい値 (SHGFP_TYPE_CURRENT は 0、2 と 3 は 0 と同じ)。
const TYPE_MOST: u32 = 3;
/// Windows に無い、測った GUID。
const UNKNOWN_ID: [u32; 4] = [1, 2, 3, 4];
const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// `SHGetFolderPath` の引数 (持ち主、CSIDL と旗、トークン、道筋の種類、入れ物)。
type FolderPath = (Hwnd, Csidl, Handle, Flags, Va);
/// `SHGetSpecialFolderPath` の引数 (持ち主、入れ物、CSIDL、fCreate)。
type SpecialPath = (Hwnd, Va, Csidl, Bool32);

/// 文字列 `text` の、終わりの 0 を付けた `chars` の形のバイト列 (sake の利用者の道筋は ASCII の字だけ)。
///
/// # 契約
/// - 後: 文字と終わりの 0 @test(a_known_folder_is_written_and_made)
fn encoded(text: &str, chars: Encoding) -> Vec<u8> {
    let mut bytes = Vec::new();
    match chars {
        Encoding::Ansi => {
            bytes.extend_from_slice(text.as_bytes());
            bytes.push(0);
        }
        Encoding::Wide => {
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            bytes.extend_from_slice(&[0, 0]);
        }
    }
    bytes
}

/// フォルダー `folder` を `asked` で尋ねた後の始末: 記憶域にフォルダーがあるようにして、最後のエラーと `value` を答える。
fn found(state: &mut dyn Shell, folder: Folder, asked: Asked, value: u32) -> Result<Answer, Halt> {
    let word = state.word();
    ensure(state, folder.parts(word))?;
    Ok(Answer::fail(state.known().lookups.after(folder, asked).error(), value))
}

/// `SHGetKnownFolderPath(GUID, 旗, トークン, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない GUID、[`known_asked`] の拒む旗、NULL でないトークン、読めない GUID、書けない出力先、取れないヒープ
/// - 後: 道筋を CoTaskMemFree で返せるブロックに書いて出力先に番地を書き、S_OK。知らない GUID は出力先に NULL を書いて [`NOT_FOUND`]、最後のエラーは 0 @test(a_folder_id_gives_its_path_in_a_block) @test(sake::guests folderw::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、記憶域の失敗。
pub fn sh_get_known_folder_path(state: &mut dyn Shell, (id, flags, token, out): (Va, Flags, Handle, WordOut)) -> Result<Answer, Halt> {
    if token.0 != 0 {
        return Err(refused(Shell32Case::FolderToken));
    }
    let Some(asked) = known_asked(flags.0) else {
        return Err(refused(Shell32Case::FolderFlags));
    };
    let id = refuse_fault(guest(state).words::<4>(id), Shell32Case::UnreadableFolderId)?;
    let Some(folder) = Folder::of_id(id) else {
        if id != UNKNOWN_ID {
            return Err(refused(Shell32Case::UnmeasuredFolder));
        }
        refuse_fault(guest(state).write(out.at(), &out.encoded(0)), Shell32Case::UnwritableOut)?;
        return Ok(Answer::fail(WinError::SUCCESS, NOT_FOUND));
    };
    let word = state.word();
    let path = if asked == Asked::Default { folder.default_path(word) } else { folder.path(word) };
    give(state, &encoded(&path, Encoding::Wide), out)?;
    found(state, folder, asked, S_OK)
}

/// `SHGetFolderPath` の A か W。
///
/// # 契約
/// - 拒む: 測っていない番号、[`path_creates`] の拒む旗、3 を超える道筋の種類、NULL でないトークン、書けない入れ物
/// - 後: 道筋と終わりの 0 を入れ物に書いて S_OK。CSIDL_DRIVES と仮想のフォルダーは E_FAIL と最後のエラー 0、知らない番号は E_INVALIDARG で、どちらも入れ物に触れない (知らない番号は最後のエラーにも) @test(sake::guests folderw::the_default_host_matches_windows) @test(sake::guests shdir::the_default_host_matches_windows)
fn folder_path(state: &mut dyn Shell, chars: Encoding, (_, csidl, token, kind, buffer): FolderPath) -> Result<Answer, Halt> {
    if token.0 != 0 {
        return Err(refused(Shell32Case::FolderToken));
    }
    let (number, flags) = split_csidl(csidl.0);
    let Some(creates) = path_creates(flags).filter(|_| kind.0 <= TYPE_MOST) else {
        return Err(refused(Shell32Case::FolderFlags));
    };
    let folder = match place(number) {
        Some(Place::Folder(folder)) => folder,
        Some(Place::Drives | Place::Virtual(_)) => return Ok(Answer::fail(WinError::SUCCESS, E_FAIL)),
        Some(Place::Unknown) => return Ok(Answer::new(E_INVALIDARG)),
        Some(Place::Network) | None => return Err(refused(Shell32Case::UnmeasuredFolder)),
    };
    let word = state.word();
    let default = kind.0 == TYPE_DEFAULT;
    let path = if default { folder.default_path(word) } else { folder.path(word) };
    refuse_fault(guest(state).write(buffer, &encoded(&path, chars)), Shell32Case::UnwritableBuffer)?;
    let asked = if creates {
        Asked::Create
    } else if default {
        Asked::Default
    } else {
        Asked::Current
    };
    found(state, folder, asked, S_OK)
}

/// `SHGetFolderPathA(持ち主, CSIDL と旗, トークン, 道筋の種類, 入れ物)`。
///
/// # Errors
/// [`folder_path`] の拒むもの。
pub fn sh_get_folder_path_a(state: &mut dyn Shell, args: FolderPath) -> Result<Answer, Halt> {
    folder_path(state, Encoding::Ansi, args)
}

/// `SHGetFolderPathW(持ち主, CSIDL と旗, トークン, 道筋の種類, 入れ物)`。
///
/// # Errors
/// [`folder_path`] の拒むもの。
pub fn sh_get_folder_path_w(state: &mut dyn Shell, args: FolderPath) -> Result<Answer, Halt> {
    folder_path(state, Encoding::Wide, args)
}

/// `SHGetSpecialFolderPath` の A か W。
///
/// # 契約
/// - 拒む: [`path_creates`] の拒む旗、測っていない番号、書けない入れ物
/// - 後: 道筋と終わりの 0 を書いて TRUE。道筋の無い番号は FALSE と最後のエラー 0、知らない番号は FALSE で、どちらも入れ物に触れない @test(sake::guests krkrpaths::the_default_host_matches_windows) @test(sake::guests shpaths::the_default_host_matches_windows)
fn special_path(state: &mut dyn Shell, chars: Encoding, (_, buffer, csidl, create): SpecialPath) -> Result<Answer, Halt> {
    let (number, flags) = split_csidl(csidl.0);
    let Some(creates) = path_creates(flags) else {
        return Err(refused(Shell32Case::FolderFlags));
    };
    let folder = match place(number) {
        Some(Place::Folder(folder)) => folder,
        Some(Place::Drives) => return Ok(Answer::fail(WinError::SUCCESS, FALSE)),
        Some(Place::Unknown) => return Ok(Answer::new(FALSE)),
        Some(Place::Network | Place::Virtual(_)) | None => return Err(refused(Shell32Case::UnmeasuredFolder)),
    };
    let path = folder.path(state.word());
    refuse_fault(guest(state).write(buffer, &encoded(&path, chars)), Shell32Case::UnwritableBuffer)?;
    found(state, folder, if create.0 != 0 || creates { Asked::Create } else { Asked::Current }, TRUE)
}

/// `SHGetSpecialFolderPathA(持ち主, 入れ物, CSIDL, fCreate)`。
///
/// # Errors
/// [`special_path`] の拒むもの。
pub fn sh_get_special_folder_path_a(state: &mut dyn Shell, args: SpecialPath) -> Result<Answer, Halt> {
    special_path(state, Encoding::Ansi, args)
}

/// `SHGetSpecialFolderPathW(持ち主, 入れ物, CSIDL, fCreate)`。
///
/// # Errors
/// [`special_path`] の拒むもの。
pub fn sh_get_special_folder_path_w(state: &mut dyn Shell, args: SpecialPath) -> Result<Answer, Halt> {
    special_path(state, Encoding::Wide, args)
}

/// `IsUserAnAdmin()`。
///
/// # 契約
/// - 後: 昇格していれば TRUE、他は FALSE。最後のエラーは変えない @test(only_an_elevated_process_is_an_admin) @test(sake::guests shpaths::the_default_host_matches_windows)
///
/// # Errors
/// 無い。
pub fn is_user_an_admin(state: &mut dyn Shell, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(if state.files().elevated() { TRUE } else { FALSE }))
}

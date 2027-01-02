//! ファイルのアイコンを取り出す (`ExtractIconA`)。
//!
//! Windows 実機 (guest/seldir.golden、808) で測った、SHGetFileInfoA の答えた在る所から取り出す呼び方と、guest/dxutwin.golden の icon で測った、実行ファイル自身から取り出す呼び方:
//! - imageres.dll の -3 (フォルダー) は、呼ぶたびに共有でない新しいアイコンを返し、最後のエラーは ERROR_RESOURCE_ENUM_USER_STOP。
//! - imageres.dll に無い番号 -31999 は 0 で、最後のエラーは 0。
//! - 無いファイルと途中の無い道筋は 0 と ERROR_FILE_NOT_FOUND、空の名前は 0 と ERROR_INVALID_PARAMETER。
//! - 実行ファイル自身のパスと番号 0 は、最初のアイコンの組から共有でない新しいアイコンを作って返し、最後のエラーは
//!   ERROR_RESOURCE_ENUM_USER_STOP (資源の列挙を番号の所で止める)。
//!
//! guest/iconnumbers.golden と guest/iconnone.golden で番号の意味を測った: -1 は組の数、0 以上はディレクトリの順の組、他の負の数は
//! その番号の資源の組。無い番号は 0 で、自分の実行ファイルは最後のエラーを変えず、他のファイルは 0 にする。組の無い資源は
//! ERROR_RESOURCE_TYPE_NOT_FOUND。
//!
//! guest/exticon.golden で測った呼び方: 資源の無い実行ファイル自身はどの番号も 0 と ERROR_RESOURCE_DATA_NOT_FOUND、
//! ディレクトリは 0 と ERROR_ACCESS_DENIED、アイコンの無い中身のファイルは 0 と 0。

mod picking;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_pe::Key;
use sake_winapi::args::{Hinstance, Index};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winfiles::looking::look;
use sake_winfiles::path::answer_units;
use sake_winfiles::volume::Kind;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use self::picking::Found;
use super::icons::{Place, Planes, ico_count, ico_planes};
use super::{Content, content};
use crate::cases::Shell32Case;
use crate::fileinfo::calls::is_location;
use crate::fileinfo::request::DIRECTORY_ICON;
use crate::folders::Shown;
use crate::shell::{Shell, guest, refused};

/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// 32x32 の白黒の像の AND と XOR の面。
pub type Pair = [Vec<u8>; 2];

/// 取り出して新しく作る、共有でないアイコンの元。面は、描ける像があるときだけ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Extracted {
    /// シェルのフォルダー。
    Folder,
    /// 実行ファイル自身の資源のアイコンの組。
    Own(Key, Option<Pair>),
    /// 他のファイルの中身。
    File(Option<Pair>),
}

/// imageres.dll のアイコンの番号の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemIcon {
    /// フォルダー。
    Folder,
    /// 無い番号。
    Absent,
}

/// imageres.dll のアイコンの番号 `index` (符号つき) の指すもの。測った番号は -3 と -31999 だけ。
const fn system_icon(index: u32) -> Result<SystemIcon, Shell32Case> {
    match index.cast_signed() {
        DIRECTORY_ICON => Ok(SystemIcon::Folder),
        -31999 => Ok(SystemIcon::Absent),
        _ => Err(Shell32Case::ExtractIconIndex),
    }
}

/// 扱わないファイル。
fn strange() -> Halt {
    refused(Shell32Case::ExtractIconFile)
}

/// 新しいアイコン `icon` と最後のエラー `error` の答え。
fn made(state: &mut dyn Shell, icon: Extracted, error: WinError) -> Result<Answer, Halt> {
    let icon = state.extracted(icon).ok_or_else(|| refused(Shell32Case::IconHandlesExhausted))?;
    Ok(Answer::fail(error, icon))
}

/// 動いている実行ファイル自身の番号 `index` のアイコン。組の数と無い番号は最後のエラーを変えない。
fn of_own(state: &mut dyn Shell, index: u32) -> Result<Answer, Halt> {
    let Some((base, resources)) = state.own_resources() else {
        return Ok(Answer::fail(WinError::RESOURCE_DATA_NOT_FOUND, 0));
    };
    let found = picking::from_resources(&resources, index, |data| {
        let at = Place { rva: data.rva, size: data.size }.loaded_at(base);
        guest(state).read_vec(Va::new(at), usize::try_from(data.size).ok()?).ok()
    });
    match found.ok_or_else(|| refused(Shell32Case::UnreadableIconFile))? {
        Found::NoGroups => Ok(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0)),
        Found::Count(count) => Ok(Answer::new(count)),
        Found::Out => Ok(Answer::new(0)),
        Found::Icon(name, planes) => made(state, Extracted::Own(name.ok_or_else(strange)?, planes), WinError::RESOURCE_ENUM_USER_STOP),
    }
}

/// ファイルの中身 `bytes` の番号 `index` のアイコンの答え。
///
/// アイコンの無い中身は 0、PE は資源が無いと ERROR_RESOURCE_DATA_NOT_FOUND、組が無いと ERROR_RESOURCE_TYPE_NOT_FOUND、組は新しいアイコンと
/// ERROR_RESOURCE_ENUM_USER_STOP。アイコンとカーソルとビットマップのファイルは [`picking::from_picture`] で、ビットマップのアイコンは
/// ERROR_INVALID_HANDLE。他の答えは最後のエラー 0。
fn of_bytes(state: &mut dyn Shell, bytes: &[u8], index: u32) -> Result<Answer, Halt> {
    // 組のアイコンを返した後の最後のエラーは、実行ファイル、アイコンとカーソルのファイル、ビットマップで違う。
    let (found, error) = match content(bytes) {
        Content::Plain => return Ok(Answer::fail(WinError::SUCCESS, 0)),
        Content::Picture if ico_count(bytes).is_some() => (picking::from_picture(ico_planes(bytes).map(Planes::into_pair), index), WinError::SUCCESS),
        Content::Picture if bytes.starts_with(b"BM") => (picking::from_picture(None, index), WinError::INVALID_HANDLE),
        Content::Picture => return Err(strange()),
        Content::Executable => {
            let (contents, resources) = picking::image_of(bytes).ok_or_else(strange)?;
            let Some(resources) = resources else {
                return Ok(Answer::fail(WinError::RESOURCE_DATA_NOT_FOUND, 0));
            };
            let found = picking::from_resources(&resources, index, |data| Place { rva: data.rva, size: data.size }.bytes_in(&contents).map(<[u8]>::to_vec));
            (found.ok_or_else(strange)?, WinError::RESOURCE_ENUM_USER_STOP)
        }
    };
    match found {
        Found::NoGroups => Ok(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0)),
        Found::Count(count) => Ok(Answer::fail(WinError::SUCCESS, count)),
        Found::Out => Ok(Answer::fail(WinError::SUCCESS, 0)),
        Found::Icon(_, planes) => made(state, Extracted::File(planes), error),
    }
}

/// `ExtractIconA(hInst, ファイル, 番号)`。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、imageres.dll の -3 と -31999 の他の番号、開けないファイル、読めない PE、アイコンとカーソルとビットマップの他の絵 (RIFF)、尽きたハンドル
/// - 後: 新しいアイコンか 0 と、最後のエラー。空の名前は ERROR_INVALID_PARAMETER、無ければ ERROR_FILE_NOT_FOUND、ディレクトリは ERROR_ACCESS_DENIED、空のファイルは 0 @test(every_source_makes_its_own_icon) @test(a_file_is_read_before_the_answer) @test(sake::guests seldir::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests iconnumbers::the_default_host_matches_windows) @test(sake::guests exticon::the_default_host_matches_windows) @test(sake::guests oncemarks::the_default_host_matches_windows)
pub struct ExtractIconA;

impl Operation for ExtractIconA {
    type Args = (Hinstance, Va, Index);
    type State<'a> = &'a mut dyn Shell;
    type Ask = ReadWhole;
    type Next = u32;

    fn start(state: &mut dyn Shell, (_instance, file, Index(index)): Self::Args) -> Result<Step<ReadWhole, u32>, Halt> {
        let case = Shell32Case::UnreadableIconFile;
        let name = refuse_fault(guest(state).c_string(file, MAX_PATH), case)?.ok_or_else(|| refused(case))?;
        if name.is_empty() {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        }
        if answer_units(&state.exe_path(), state.code_page()).is_ok_and(|path| path.eq_ignore_ascii_case(&name)) {
            return of_own(state, index).map(Step::Done);
        }
        if is_location(&name) {
            let icon = system_icon(index).map_err(refused)?;
            state.known().lookups.shown(Shown::Icon);
            return Ok(Step::Done(match icon {
                SystemIcon::Absent => Answer::fail(WinError::SUCCESS, 0),
                SystemIcon::Folder => made(state, Extracted::Folder, WinError::RESOURCE_ENUM_USER_STOP)?,
            }));
        }
        match look(state.files(), file, Encoding::Ansi)? {
            Ok(seen) => Ok(match seen.kind {
                Kind::File => Step::Ask(ReadWhole { path: seen.path, writers: Writers::Allowed }, index),
                Kind::Directory => Step::Done(Answer::fail(WinError::ACCESS_DENIED, 0)),
            }),
            Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND) => Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0))),
            Err(_) => Err(strange()),
        }
    }

    fn resume(state: &mut dyn Shell, index: u32, read: Result<Vec<u8>, Unread>) -> Result<Step<ReadWhole, u32>, Halt> {
        Ok(Step::Done(match read {
            Ok(bytes) => of_bytes(state, &bytes, index)?,
            Err(Unread::Empty) => Answer::fail(WinError::SUCCESS, 0),
            Err(Unread::Missing) => Answer::fail(WinError::FILE_NOT_FOUND, 0),
            Err(Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => return Err(strange()),
        }))
    }
}

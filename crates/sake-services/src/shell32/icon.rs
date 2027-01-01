//! ファイルのアイコンを取り出す (shell32 の `ExtractIconA`)。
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

use sake::win::args::{Hinstance, Index};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake::win::kernel32::look::Kind;
use sake::win::leaf::Finished;
use sake::win::{Answered, Pending, Whole, state};
use sake::win::api::Dll;
use sake_kernel32::file::answer_whole;
use sake_kernel32::folders::Named;
use sake_shell32_core::extract::{Content, content};
use self::picking::Found;
use sake_shell32_core::extract::icons::{Place, Planes, ico_count, ico_planes};
use sake::win::error::WinError;
use crate::shell32::{Shell32, needs};

mod picking;
#[cfg(kani)]
mod proofs;

/// アイコンを取り出す関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "ExtractIconA", portable extract_icon_a),
];

/// 関数の名前。
const API: &str = "ExtractIconA";
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// システムのアイコンの DLL の番号の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemIcon {
    /// フォルダー。
    Folder,
    /// 無い番号。
    Absent,
}

/// imageres.dll の番号 `index` のアイコン。
///
/// # 契約
/// - 拒む: -3 と -31999 の他の番号 (Windows で測っていない) は ExtractIconIndex
/// - 後: -3 はフォルダー、-31999 は無い番号 @kani(shell_system_icon)
#[flux_rs::spec(fn(u32) -> Result<SystemIcon, Shell32Case>)]
const fn system_icon(index: u32) -> Result<SystemIcon, Shell32Case> {
    match index.cast_signed() {
        sake_shell32_core::fileinfo::request::DIRECTORY_ICON => Ok(SystemIcon::Folder),
        -31999 => Ok(SystemIcon::Absent),
        _ => Err(Shell32Case::ExtractIconIndex),
    }
}

/// `ExtractIconA(インスタンス, ファイル, 番号)`。インスタンスは答えを変えない。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、[`system_icon`] の拒む番号、[`of_own`] と [`of_file`] の拒むもの、尽きたハンドルは
///   `Unsupported`
/// - 後: このファイルの頭の規則の答え。imageres.dll なら [`sake_shell32_core::folders::Shown::Icon`] の組を覚えさせる。他のファイルは
///   全体の読み込みを出してスレッドを止め、[`settled`] で答える @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests exticon::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hinstance, Va, Index)) -> Result<Reply, End>)]
fn extract_icon_a(ctx: &mut Ctx<'_, '_, Shell32>, (_instance, file, index): (Hinstance, Va, Index)) -> Result<Reply, End> {
    let unreadable = unsupported(API, Shell32Case::UnreadableIconFile);
    let name = abi::read_name(ctx.process(), ctx.env(), file, MAX_PATH, unreadable).or_unsupported(API, Shell32Case::UnreadableIconFile)?;
    if name.is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if needs::exe_path(ctx).is_some_and(|path| path.eq_ignore_ascii_case(&name)) {
        return of_own(ctx, index.0);
    }
    if !sake_shell32_core::fileinfo::calls::is_location(&name) {
        return of_file(ctx, file, index.0);
    }
    let icon = system_icon(index.0).map_err(|case| unsupported(API, case))?;
    ctx.dll_mut().known.lookups.shown(sake_shell32_core::folders::Shown::Icon);
    match icon {
        SystemIcon::Absent => ctx.fail(WinError::SUCCESS, 0),
        SystemIcon::Folder => {
            let icon = needs::folder_icon(ctx).ok_or(unsupported(API, Shell32Case::IconHandlesExhausted))?;
            ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon)
        }
    }
}

/// 実行ファイル自身の ExtractIconA。
///
/// # 契約
/// - 拒む: 読めない資源、尽きたハンドルは `Unsupported`
/// - 後: 資源が無ければ 0 と ERROR_RESOURCE_DATA_NOT_FOUND、組が無ければ 0 と ERROR_RESOURCE_TYPE_NOT_FOUND。組の数と無い番号は
///   最後のエラーを変えない。組は新しいアイコンと ERROR_RESOURCE_ENUM_USER_STOP @test(sake::guests iconnumbers::the_default_host_matches_windows) @test(sake::guests exticon::the_default_host_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows)
fn of_own(ctx: &mut Ctx<'_, '_, Shell32>, index: u32) -> Result<Reply, End> {
    let Some((base, resources)) = needs::own_resources(ctx) else {
        return ctx.fail(WinError::RESOURCE_DATA_NOT_FOUND, 0);
    };
    let found = picking::from_resources(&resources, index, |data| {
        let at = Place { rva: data.rva, size: data.size }.loaded_at(base);
        abi::read_vec(ctx.process(), ctx.env(), Va::new(at), usize::try_from(data.size).ok()?).ok()
    });
    match found.ok_or(unsupported(API, Shell32Case::UnreadableIconFile))? {
        Found::NoGroups => ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0),
        Found::Count(count) => Ok(Reply::Return(count)),
        Found::Out => Ok(Reply::Return(0)),
        Found::Icon(name, planes) => {
            let name = name.ok_or(unsupported(API, Shell32Case::ExtractIconFile))?;
            let icon = needs::icon_of(ctx, name, planes).map_err(|case| unsupported(API, case))?;
            ctx.fail(WinError::RESOURCE_ENUM_USER_STOP, icon)
        }
    }
}

/// ファイルの中身 `bytes` の番号 `index` のアイコンの答え。
///
/// # 契約
/// - 拒む: 読めない PE、アイコンとカーソルとビットマップの他の絵 (RIFF) は `ExtractIconFile`、尽きたハンドルは
///   [`Shell32Case::IconHandlesExhausted`]
/// - 後: アイコンの無い中身は 0、PE は資源の無いと ERROR_RESOURCE_DATA_NOT_FOUND、組が無いと ERROR_RESOURCE_TYPE_NOT_FOUND、組は
///   新しいアイコンと ERROR_RESOURCE_ENUM_USER_STOP。アイコンとカーソルとビットマップのファイルは [`picking::from_picture`] で、
///   ビットマップのアイコンは ERROR_INVALID_HANDLE。他の答えは最後のエラー 0 @test(sake::guests iconnumbers::the_default_host_matches_windows) @test(sake::guests exticon::the_default_host_matches_windows)
fn of_bytes(ctx: &mut Ctx<'_, '_, Shell32>, bytes: &[u8], index: u32) -> Result<Answered, End> {
    let refused = || unsupported(API, Shell32Case::ExtractIconFile);
    // 組のアイコンを返した後の最後のエラーは、実行ファイル、アイコンとカーソルのファイル、ビットマップで違う。
    let (found, icon_error) = match content(bytes) {
        Content::Plain => return Ok(Answered { value: 0, error: WinError::SUCCESS }),
        Content::Picture if ico_count(bytes).is_some() => (picking::from_picture(ico_planes(bytes).map(Planes::into_pair), index), WinError::SUCCESS),
        Content::Picture if bytes.starts_with(b"BM") => (picking::from_picture(None, index), WinError::INVALID_HANDLE),
        Content::Picture => return Err(refused()),
        Content::Executable => {
            let (contents, resources) = picking::image_of(bytes).ok_or_else(refused)?;
            let Some(resources) = resources else {
                return Ok(Answered { value: 0, error: WinError::RESOURCE_DATA_NOT_FOUND });
            };
            let found = picking::from_resources(&resources, index, |data| Place { rva: data.rva, size: data.size }.bytes_in(&contents).map(<[u8]>::to_vec));
            (found.ok_or_else(refused)?, WinError::RESOURCE_ENUM_USER_STOP)
        }
    };
    Ok(match found {
        Found::NoGroups => Answered { value: 0, error: WinError::RESOURCE_TYPE_NOT_FOUND },
        Found::Count(count) => Answered { value: count, error: WinError::SUCCESS },
        Found::Out => Answered { value: 0, error: WinError::SUCCESS },
        Found::Icon(_, planes) => {
            let value = needs::file_icon(ctx, planes).map_err(|case| unsupported(API, case))?;
            Answered { value, error: icon_error }
        }
    })
}

/// 実行ファイル自身でも imageres.dll でもないファイル `file` の ExtractIconA。
///
/// # 契約
/// - 拒む: 開けないファイルは `ExtractIconFile`
/// - 後: 無ければ 0 と ERROR_FILE_NOT_FOUND、ディレクトリは 0 と ERROR_ACCESS_DENIED、空のファイルは 0 と 0、他は全体の読み込みを
///   出してスレッドを止める @test(sake::guests exticon::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, u32) -> Result<Reply, End>)]
fn of_file(ctx: &mut Ctx<'_, '_, Shell32>, file: Va, index: u32) -> Result<Reply, End> {
    match needs::path_kind(ctx, API, file.get())? {
        Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND) => return ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Kind::Directory) => return ctx.fail(WinError::ACCESS_DENIED, 0),
        Ok(Kind::File) => {}
        Err(_) => return Err(unsupported(API, Shell32Case::ExtractIconFile)),
    }
    let Named::Path(path) = needs::read_path(ctx, API, file.get())? else {
        return Err(unsupported(API, Shell32Case::ExtractIconFile));
    };
    match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Empty) => ctx.fail(WinError::SUCCESS, 0),
        Ok(Started::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().reads.insert(io, index);
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Shell32), answer: None }))
        }
        Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => Err(unsupported(API, Shell32Case::ExtractIconFile)),
    }
}

/// 読み込みが終端した。[`of_bytes`] で答えて、ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、[`of_bytes`] の拒むものは
///   `ExtractIconFile`
/// - 後: [`of_bytes`] の答え @test(sake::guests exticon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 要求を外した後で止まる
/// - 順序: 答えてからファイルを閉じる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Shell32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Some(index) = ctx.dll_mut().reads.remove(&finished.io) else {
        return Err(state("登録の無いアイコンの読み込み"));
    };
    let ends = (state("アイコンを読んでいるファイルが表に無い"), unsupported(API, Shell32Case::ExtractIconFile));
    answer_whole(ctx, finished, ends, |ctx, bytes| of_bytes(ctx, bytes, index))
}

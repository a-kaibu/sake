//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA`) と、名前を調べる関数 (`GetFileAttributesA`)、現在のディレクトリ
//! (`GetCurrentDirectoryA`・`SetCurrentDirectoryA`)。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::path::resolve`] で記憶域の道筋にし、変更は記憶域
//! ([`crate::host::Storage::change`]) に任せる。記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う
//! (guest/folders.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::path::{Ending, MAX_PATH_CHARS, PathError, current_name, ending_of, resolve, resolve_ending, resolve_wide};
use crate::win::{Env, Reply, access_violation, state};
use crate::end::End;
use kome::ProcessId;
use crate::guest::Va;
use crate::host::{Change, Create, HostPath, OpenHow, StorageError};
use crate::text::Wtf8;
use crate::win::ctx::{Capacity, Ctx};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::fullpath::{full_name, name_error};
use crate::svc::stamps::Entry;
use crate::svc::attributes::{self, Attributes, Marks};

/// ディレクトリとファイルを作る・消す関数と、名前を調べる関数。
pub static APIS: [Api; 15] = [
    api!(Kernel32, "CreateDirectoryA", create_directory_a),
    api!(Kernel32, "CreateDirectoryW", create_directory_w),
    api!(Kernel32, "RemoveDirectoryA", remove_directory_a),
    api!(Kernel32, "RemoveDirectoryW", remove_directory_w),
    api!(Kernel32, "DeleteFileA", delete_file_a),
    api!(Kernel32, "DeleteFileW", delete_file_w),
    api!(Kernel32, "GetFileAttributesA", get_file_attributes_a),
    api!(Kernel32, "GetFileAttributesW", get_file_attributes_w),
    api!(Kernel32, "GetCurrentDirectoryA", get_current_directory_a),
    api!(Kernel32, "SetCurrentDirectoryA", set_current_directory_a),
    api!(Kernel32, "SetCurrentDirectoryW", set_current_directory_w),
    api!(Kernel32, "GetWindowsDirectoryA", get_windows_directory_a),
    api!(Kernel32, "GetSystemDirectoryA", get_system_directory_a),
    api!(Kernel32, "GetTempPathA", get_temp_path_a),
    api!(Kernel32, "GetDriveTypeA", get_drive_type_a),
];

/// Windows のディレクトリの名前 (`C:\\Windows`、CI の Windows 実機と同じ、guest/windir.golden)。
const WINDOWS: &str = "Windows";
/// Windows のディレクトリの下の一時のディレクトリの名前。
const TEMP: &str = "Temp";
/// Windows のディレクトリの下のシステムのディレクトリの名前 (32 ビットのプロセスの `GetSystemDirectoryA` も
/// `C:\Windows\system32` を返す。guest/windir.golden の sys.*)。
const SYSTEM: &str = "system32";

/// 起動のときに C: にあるディレクトリ (記憶域の根からの部分): Windows のディレクトリと、その下の一時の
/// ディレクトリとシステムのディレクトリ (Windows 実機には常にある。guest/windir.golden の attr.*)。NScripter は Windows の
/// ディレクトリに "\\temp\\" を足した所に一時のディレクトリを作り、作れるまで待ち続ける。
const SYSTEM_DIRS: [&[&str]; 3] = [&[WINDOWS], &[WINDOWS, TEMP], &[WINDOWS, SYSTEM]];

/// Windows のディレクトリと一時のディレクトリを、無ければ記憶域に作る。
///
/// # 契約
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域に `C:\\Windows` と `C:\\Windows\\Temp` と `C:\\Windows\\system32` がある (同じ名前のファイルがあればそのまま) @test(sake::guests windir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中まで作って止まる
pub(in crate::win) fn system_directories(env: &mut Env<'_>) -> Result<(), End> {
    for parts in SYSTEM_DIRS {
        let path = HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
        match env.host.change(&path, Change::CreateDirectory) {
            Ok(()) | Err(StorageError::AlreadyExists) => {}
            Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
        }
    }
    Ok(())
}

/// ディレクトリの属性。
pub(in crate::win) const FILE_ATTRIBUTE_DIRECTORY: u32 = attributes::DIRECTORY;

/// 覚えている印 `marks` の名前を `change` で消すと、読み取り専用で拒まれるか。
///
/// # 契約
/// - 後: ファイルを消すときファイルの印が READONLY を持つか、ディレクトリを消すときディレクトリの印が READONLY を持つか @test(sake::guests fileattr::the_default_host_matches_windows) @kani(read_only_refuses_removal)
#[flux_rs::sig(fn(Option<Marks>, Change) -> bool)]
pub(in crate::win) const fn read_only(marks: Option<Marks>, change: Change) -> bool {
    match (marks, change) {
        (Some(Marks::File(marks)), Change::RemoveFile) | (Some(Marks::Directory(marks)), Change::RemoveDirectory) => marks.any(attributes::READONLY),
        (Some(Marks::File(_) | Marks::Directory(_)) | None, Change::CreateDirectory | Change::RemoveFile | Change::RemoveDirectory) => false,
    }
}

/// 覚えている印 `marks` の名前をファイルとして見た GetFileAttributesA の答え。覚えていなければ作った直後のファイルと同じ
/// ARCHIVE (guest/tmpattr.golden・guest/fileattr.golden)。
///
/// # 契約
/// - 後: ファイルの印なら [`Attributes::file_bits`]、他は 0x20 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(file_attribute_bits_of_files)
///
/// 篩型で絞らない: 印はどの立つ所の組でも (そのまま答える)
#[flux_rs::sig(fn(Option<Marks>) -> u32)]
pub(in crate::win) const fn file_bits(marks: Option<Marks>) -> u32 {
    Marks::file_or(marks, Attributes::FRESH_FILE).file_bits()
}

/// 覚えている印 `marks` の名前をディレクトリとして見た GetFileAttributesA の答え。覚えていなければ DIRECTORY だけ。
///
/// # 契約
/// - 後: ディレクトリの印なら [`Attributes::directory_bits`]、他は 0x10 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(file_attribute_bits_of_files)
///
/// 篩型で絞らない: 印はどの立つ所の組でも (そのまま答える)
#[flux_rs::sig(fn(Option<Marks>) -> u32)]
pub(in crate::win) const fn directory_bits(marks: Option<Marks>) -> u32 {
    match marks {
        Some(Marks::Directory(marks)) => marks.directory_bits(),
        Some(Marks::File(_)) | None => Attributes::FRESH_DIRECTORY.directory_bits(),
    }
}
/// 根 (C:\) の属性: 隠し・システム・ディレクトリ (guest/widefiles.golden の attr.root・attr.root_a)。
const ROOT_ATTRIBUTES: u32 = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_DIRECTORY;
/// FILE_ATTRIBUTE_HIDDEN。
const FILE_ATTRIBUTE_HIDDEN: u32 = attributes::HIDDEN;
/// FILE_ATTRIBUTE_SYSTEM。
const FILE_ATTRIBUTE_SYSTEM: u32 = attributes::SYSTEM;
/// 属性を得られなかった。
pub(in crate::win) const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// 記憶域の変更の失敗を、その変更をする関数の Windows のエラーにする。
///
/// # 契約
/// - 拒む: その変更では起きない失敗と `Failed` は `None` (実行を止める)
/// - 後: CreateDirectoryA は既にあれば ERROR_ALREADY_EXISTS。RemoveDirectoryA は空でなければ ERROR_DIR_NOT_EMPTY、ファイルなら ERROR_DIRECTORY。DeleteFileA はディレクトリなら ERROR_ACCESS_DENIED。どれも、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、拒まれれば ERROR_ACCESS_DENIED @test(sake::guests folders::the_default_host_matches_windows)
const fn guest_error(change: Change, error: StorageError) -> Option<WinError> {
    match (change, error) {
        (_, StorageError::NotFound) => Some(WinError::FILE_NOT_FOUND),
        (_, StorageError::PathNotFound) => Some(WinError::PATH_NOT_FOUND),
        (_, StorageError::AccessDenied) | (Change::RemoveFile, StorageError::IsDirectory) => Some(WinError::ACCESS_DENIED),
        (Change::CreateDirectory, StorageError::AlreadyExists) => Some(WinError::ALREADY_EXISTS),
        (Change::RemoveDirectory, StorageError::NotEmpty) => Some(WinError::DIR_NOT_EMPTY),
        (Change::RemoveDirectory, StorageError::NotDirectory) => Some(WinError::DIRECTORY),
        (Change::CreateDirectory | Change::RemoveDirectory, StorageError::IsDirectory)
        | (Change::RemoveDirectory | Change::RemoveFile, StorageError::AlreadyExists)
        | (Change::CreateDirectory | Change::RemoveFile, StorageError::NotEmpty | StorageError::NotDirectory)
        | (_, StorageError::Failed) => None,
    }
}

/// ゲストの名前を読んで記憶域の道筋にした結果。
pub(crate) enum Named {
    /// 記憶域の根からの道筋。
    Path(HostPath),
    /// ゲストへ返すエラー。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 名前の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chars {
    /// 既定の ANSI コードページのバイト (A 版の関数)。
    Ansi,
    /// UTF-16 (W 版の関数)。
    Wide,
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋にする。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒むもの
/// - 後: `read_path_ending` の道筋 (終わり方は捨てる) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Named, End>)]
pub(crate) fn read_path_in(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    Ok(read_path_ending(ctx, api, name, chars)?.0)
}

/// 読んで解釈した名前。
enum Spelled {
    /// `resolve` の答え (道筋と名前の終わり方か、道筋を作れなかった理由)。
    Name(Result<(HostPath, Ending), PathError>),
    /// 読めなかったときの、呼び出し元のスレッドの access violation。
    Raise(Reply),
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読んで解釈する。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: `resolve` の答えと、名前 (文字にしたもの) の終わり方。読めなければ `Raise` @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Spelled, End>)]
fn spelled(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Spelled, End> {
    let at = ctx.at();
    Ok(match chars {
        Chars::Ansi => match read_name(ctx.process(), ctx.env(), at, api, name)? {
            Ok(text) => Spelled::Name(resolve_ending(&text, ctx.core().code_page, &ctx.dll().current_dir)),
            Err(reply) => Spelled::Raise(reply),
        },
        Chars::Wide => {
            if name == 0 {
                return Err(unsupported(api, Kernel32Case::NullName));
            }
            match abi::read_wide(ctx.process(), ctx.env(), Va::new(name), MAX_PATH_CHARS.saturating_add(1)).or_fault()? {
                Ok(Some(text)) => Spelled::Name(resolve_wide(&text, &ctx.dll().current_dir).map(|path| (path, ending_of(text.units())))),
                Ok(None) => return Err(unsupported(api, Kernel32Case::NameOverMaxPath)),
                Err(fault) => Spelled::Raise(Reply::Raise(access_violation(at.eip, fault))),
            }
        }
    })
}

/// 解釈した名前 `path` の終わり方 (根には名前の部分が無いので、区切りで終わっても名前の終わり)。
///
/// # 契約
/// - 後: 部分があれば `ending`、根なら `Name` @test(sake::guests fileattr::the_default_host_matches_windows)
fn part_ending(path: &HostPath, ending: Ending) -> Ending {
    if path.parts().is_empty() { Ending::Name } else { ending }
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋と名前の終わり方にする。
///
/// # 契約
/// - 拒む: [`spelled`] の拒むもの、`resolve` の扱わない道筋なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 道筋と、名前 (文字にしたもの) が名前の部分の後の区切りで終わるか。`resolve` の拒む名前はそのエラーの `Fail`、読めなければ呼び出し元のスレッドの access violation の `Raise` @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<(Named, Ending), End>)]
pub(crate) fn read_path_ending(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<(Named, Ending), End> {
    match spelled(ctx, api, name, chars)? {
        Spelled::Name(Ok((path, ending))) => {
            let ending = part_ending(&path, ending);
            Ok((Named::Path(path), ending))
        }
        Spelled::Name(Err(PathError::Guest(error))) => Ok((Named::Fail(error), Ending::Name)),
        Spelled::Name(Err(PathError::Unsupported(case))) => Err(unsupported(api, case)),
        Spelled::Raise(reply) => Ok((Named::Raise(reply), Ending::Name)),
    }
}

/// ANSI 版のファイルの関数 `api` の名前の引数 `name` のバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前のバイト。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(crate) fn read_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if name == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    // 名前の変換は呼び出し元のスレッドの中で行うので、読めなければ例外になる。
    abi::read_name(process, env, Va::new(name), MAX_PATH_CHARS, unsupported(api, Kernel32Case::NameOverMaxPath)).or_raise(at)
}

/// 名前 `name` の道筋を `change` で変える。
///
/// # 契約
/// - 拒む: `read_path` の拒むもの、名前の無い道筋 (根や `.`) を消すこと、現在のディレクトリを消すこと、FILE_SHARE_DELETE で開いているファイルを消すこと、`guest_error` の写さない記憶域の失敗なら `End`
/// - 後: 名前と記憶域の失敗は Windows と同じ最後のエラーで FALSE。FILE_SHARE_DELETE の無いハンドルで開いているファイルを消すなら ERROR_SHARING_VIOLATION で FALSE。根を作るなら ERROR_ALREADY_EXISTS で FALSE。他は変えて TRUE (最後のエラーは変えない) @test(sake::guests folders::the_default_host_matches_windows) @test(sake::guests secdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、開いているファイルを確かめてから記憶域で変える
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars, Change) -> Result<Reply, End>)]
fn change(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars, change: Change) -> Result<Reply, End> {
    let path = match read_path_in(ctx, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, FALSE),
        Named::Raise(reply) => return Ok(reply),
    };
    if path.parts().is_empty() {
        // 根 (`C:\`、根が今のディレクトリなら `C:`) を作るのは、ゲームを動かす利用者の実機 (808、管理者の昇格無し) では
        // 在るディレクトリと同じ ERROR_ALREADY_EXISTS。CI の Windows (GitHub の runner) は ERROR_ACCESS_DENIED を返し、
        // 環境で分かれるので縦断試験の golden には載せない (docs/measured/kernel32.md)。根を消すのは測っていない。
        if matches!(change, Change::CreateDirectory) {
            return ctx.fail(WinError::ALREADY_EXISTS, FALSE);
        }
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    if matches!(change, Change::RemoveDirectory) && path.folded() == ctx.dll().current_dir.folded() {
        return Err(unsupported(api, Kernel32Case::DeleteCurrentDirectory));
    }
    if matches!(change, Change::RemoveFile) {
        let shares = ctx.core().files.shares(&path.folded());
        if shares.iter().any(|share| !share.delete) {
            return ctx.fail(WinError::SHARING_VIOLATION, FALSE);
        }
        if !shares.is_empty() {
            return Err(unsupported(api, Kernel32Case::OpenedWithShareDelete));
        }
    }
    // 読み取り専用のファイルとディレクトリは消さない (guest/fileattr.golden の attr.readonly.delete・rodir.remove)。
    if read_only(ctx.core().files.marks(&path.folded()), change) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    match ctx.env().host.change(&path, change) {
        Ok(()) => {
            let now = ctx.env().host.wall().utc;
            let files = &mut ctx.parts().1.files;
            match change {
                Change::RemoveFile => files.removed(&path.folded(), Entry::File, now),
                Change::RemoveDirectory => files.removed(&path.folded(), Entry::Directory, now),
                Change::CreateDirectory => {
                    files.stamps().born(path.folded(), Entry::Directory, now);
                }
            }
            Ok(Reply::Return(TRUE))
        }
        Err(error) => match guest_error(change, error) {
            Some(guest) => ctx.fail(guest, FALSE),
            None => Err(End::Host(error)),
        },
    }
}

/// ディレクトリを作る関数のセキュリティ属性 `security` (SECURITY_ATTRIBUTES の番地) を確かめる。記述子の無い属性は
/// 長さと継ぐ旗に依らず NULL と同じ (ディレクトリはハンドルを返さないので継ぐ旗は効かない、guest/secdir.golden)。
///
/// # 契約
/// - 拒む: 記述子のある属性 (Windows で測っていない)、記述子の欄を読めない属性は `Unsupported`
/// - 後: NULL か記述子の無い属性なら `Ok(())` @test(sake::guests secdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述子の欄を読む途中で止まる
///
/// 篩型で絞らない: ゲストの番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
fn directory_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: u32) -> Result<(), End> {
    let Some(field) = descriptor_field(security) else { return Ok(()) };
    let mut descriptor = [0; 4];
    abi::read_into(ctx.process(), ctx.env(), Va::new(field), &mut descriptor).or_unsupported(api, Kernel32Case::UnreadableSecurityAttributes)?;
    if !plain_descriptor(descriptor) {
        return Err(unsupported(api, Kernel32Case::SecurityDescriptorGiven));
    }
    Ok(())
}

/// セキュリティ属性 `security` の記述子の欄 (lpSecurityDescriptor、先頭から 4 バイト目) の番地。
///
/// # 契約
/// - 拒む: NULL の属性なら `None`
/// - 後: 属性の番地 + 4 (2^32 で回る) @kani(directory_security_fields)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
#[flux_rs::sig(fn(u32) -> Option<u32>)]
const fn descriptor_field(security: u32) -> Option<u32> {
    match security {
        0 => None,
        given => Some(given.wrapping_add(4)),
    }
}

/// 記述子の欄のバイト `descriptor` が NULL の記述子か。
///
/// # 契約
/// - 後: 4 バイトが全て 0 のときだけ真 @kani(directory_security_fields)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[flux_rs::sig(fn([u8; 4]) -> bool)]
const fn plain_descriptor(descriptor: [u8; 4]) -> bool {
    u32::from_le_bytes(descriptor) == 0
}

/// # 契約
/// - 拒む: [`directory_security`] の拒む属性と、`change` の拒むもの
/// - 後: `change` の CreateDirectory の答え (記述子の無い属性は NULL と同じ) @test(sake::guests folders::the_default_host_matches_windows) @test(sake::guests secdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn create_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, security): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDirectoryA";
    directory_security(ctx, API, security)?;
    change(ctx, API, name, Chars::Ansi, Change::CreateDirectory)
}

/// # 契約
/// - 拒む: [`directory_security`] の拒む属性と `change` の拒むもの
/// - 後: CreateDirectoryA と同じ (名前は UTF-16) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn create_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, security): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDirectoryW";
    directory_security(ctx, API, security)?;
    change(ctx, API, name, Chars::Wide, Change::CreateDirectory)
}

/// # 契約
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveDirectory の答え @test(sake::guests folders::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn remove_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    change(ctx, "RemoveDirectoryA", name, Chars::Ansi, Change::RemoveDirectory)
}

/// # 契約
/// - 拒む: `change` の拒むもの
/// - 後: RemoveDirectoryA と同じ (名前は UTF-16) @test(sake::guests curdirw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn remove_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    change(ctx, "RemoveDirectoryW", name, Chars::Wide, Change::RemoveDirectory)
}

/// # 契約
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveFile の答え @test(sake::guests folders::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn delete_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    change(ctx, "DeleteFileA", name, Chars::Ansi, Change::RemoveFile)
}

/// # 契約
/// - 拒む: `change` の拒むもの
/// - 後: DeleteFileA と同じ (名前は UTF-16) @test(sake::guests namecase::the_default_host_matches_windows) @kani(folders_delete_file_errors)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn delete_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    change(ctx, "DeleteFileW", name, Chars::Wide, Change::RemoveFile)
}

/// 記憶域で開いて、ファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 拒む: `read_path` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは FILE_ATTRIBUTE_ARCHIVE で、最後のエラーは変えない。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で INVALID_FILE_ATTRIBUTES。名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES (日本語版 Windows 実機、guest/sjispath.ja-golden の attr.*) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_file_attributes_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesA", name, Chars::Ansi)
}

/// # 契約
/// - 拒む: `read_path_in` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: GetFileAttributesA と同じ (名前は UTF-16) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_file_attributes_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesW", name, Chars::Wide)
}

/// 名前の引数を調べた結果。
pub(in crate::win) enum Looked {
    /// 有る。
    There(Seen),
    /// 名前の誤りか、無い。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 有った名前。
pub(in crate::win) struct Seen {
    /// 記憶域の道筋。
    pub(in crate::win) path: HostPath,
    /// ファイルかディレクトリか。
    pub(in crate::win) kind: Kind,
    /// GetFileAttributes の答え。
    pub(in crate::win) attributes: u32,
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` の、有るものの種類と属性。
///
/// # 契約
/// - 拒む: [`spelled`] の拒むもの、`resolve` の扱わない道筋 (C: 以外のドライブの他)、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 無いドライブは ERROR_PATH_NOT_FOUND。根は隠し・システム・ディレクトリ、ディレクトリは [`directory_bits`]、ファイルは [`file_bits`] の属性。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラー @test(sake::guests attrex::the_default_host_matches_windows) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Looked, End>)]
pub(in crate::win) fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Looked, End> {
    let (path, ending) = match spelled(ctx, api, name, chars)? {
        Spelled::Name(Ok((path, ending))) => {
            let ending = part_ending(&path, ending);
            (path, ending)
        }
        Spelled::Name(Err(PathError::Guest(error))) => return Ok(Looked::Fail(error)),
        // この機械には C: しか無い (GetDriveTypeA も他のドライブを無いと答える)。
        Spelled::Name(Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC))) => return Ok(Looked::Fail(WinError::PATH_NOT_FOUND)),
        Spelled::Name(Err(PathError::Unsupported(case))) => return Err(unsupported(api, case)),
        Spelled::Raise(reply) => return Ok(Looked::Raise(reply)),
    };
    if path.parts().is_empty() {
        return Ok(Looked::There(Seen { path, kind: Kind::Directory, attributes: ROOT_ATTRIBUTES }));
    }
    let kind = match kind_of(ctx, &path, ending)? {
        Ok(kind) => kind,
        Err(error) => return Ok(Looked::Fail(error)),
    };
    let marks = ctx.core().files.marks(&path.folded());
    let attributes = match kind {
        Kind::File => file_bits(marks),
        Kind::Directory => directory_bits(marks),
    };
    Ok(Looked::There(Seen { path, kind, attributes }))
}

/// A 版か W 版の GetFileAttributes。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: 有れば [`look`] の属性で、最後のエラーは変えない。無いか名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES @test(the_japanese_host_matches_japanese_windows) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Reply, End>)]
fn file_attributes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Reply, End> {
    match look(ctx, api, name, chars)? {
        Looked::There(seen) => Ok(Reply::Return(seen.attributes)),
        Looked::Fail(error) => ctx.fail(error, INVALID_FILE_ATTRIBUTES),
        Looked::Raise(reply) => Ok(reply),
    }
}

/// UTF-16 の名前 `name` のファイルかディレクトリが有るか (shlwapi の PathFileExistsW)。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: 有れば TRUE (最後のエラーは変えない)、無いか名前の誤りはそのエラーで FALSE @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Reply, End>)]
pub(in crate::win) fn file_exists(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Reply, End> {
    match look(ctx, api, name, Chars::Wide)? {
        Looked::There(_) => Ok(Reply::Return(TRUE)),
        Looked::Fail(error) => ctx.fail(error, FALSE),
        Looked::Raise(reply) => Ok(reply),
    }
}

/// 名前の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Kind {
    /// ファイル。
    File,
    /// ディレクトリ。
    Directory,
}

/// 記憶域で開いて、道筋 `path` がファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 拒む: 無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ファイルかディレクトリ。ファイルの名前が区切りで終われば (`ending`) ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND (guest/fileattr.golden の name.trailing_slash・attr.missing*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub(in crate::win) fn kind_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, End> {
    match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            Ok(match ending {
                Ending::Name => Ok(Kind::File),
                Ending::Separator => Err(WinError::DIRECTORY),
            })
        }
        Err(StorageError::IsDirectory) => Ok(Ok(Kind::Directory)),
        Err(StorageError::NotFound) => Ok(Err(WinError::FILE_NOT_FOUND)),
        Err(StorageError::PathNotFound) => Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}

/// 道筋 `path` のファイルの今の長さ (開いていれば、その長さ)。
///
/// # 契約
/// - 拒む: 開いていないファイルを記憶域で開けなければ、その失敗
/// - 後: ファイルの今の長さ @test(sake::guests filetimes::the_default_host_matches_windows) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長さはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<u64, StorageError>)]
pub(super) fn length_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<u64, StorageError> {
    if let Some(len) = ctx.core().files.known_length(&path.folded()) {
        return Ok(len);
    }
    let opened = ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false })?;
    ctx.env().host.close(opened.file);
    Ok(opened.len)
}

/// 名前を書く入れ物 (関数ごとに引数の順が違う: GetCurrentDirectoryA は大きさが先、GetWindowsDirectoryA は
/// 入れ物が先。名前のある欄で取り違えを防ぐ)。
struct Out {
    /// 入れ物の番地。
    buffer: u32,
    /// 入れ物の大きさ (バイト)。
    size: u32,
}

/// ディレクトリの名前 `name` を `buffer` (大きさ `size`) へ書く (GetCurrentDirectoryA・GetWindowsDirectoryA)。
///
/// # 契約
/// - 拒む: NULL の入れ物と 0 でない大きさなら `api` の `Unsupported`
/// - 後: 入れ物に名前と終わりの 0 が収まれば書いて名前の長さを返す。収まらなければ (NULL と大きさ 0 も) 何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない (guest/curdir.golden の get.*、guest/windir.golden) @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests windir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Out, &[u8]) -> Result<Reply, End>)]
fn write_directory(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, Out { buffer, size }: Out, name: &[u8]) -> Result<Reply, End> {
    let at = ctx.at();
    if buffer == 0 && size != 0 {
        return Err(unsupported(api, Kernel32Case::NullBufferNonzeroSize));
    }
    let length = u32::try_from(name.len()).map_err(|_| state("ディレクトリの名前の長さ"))?;
    let (writes, returned) = directory_answer(length, size);
    if writes && let Err(reply) = abi::write_c_string(ctx.process(), ctx.env(), Va::new(buffer), name).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(returned))
}

/// 長さ `length` の名前を大きさ `size` の入れ物へ書くか、返す値。
///
/// # 契約
/// - 後: 名前と終わりの 0 が収まれば (書く, 名前の長さ)、収まらなければ (書かない, 終わりの 0 を含めた長さ) @test(sake::guests windir::the_default_host_matches_windows) @kani(directory_name_answer)
///
/// 篩型で絞らない: 長さと大きさはゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32) -> (bool, u32))]
const fn directory_answer(length: u32, size: u32) -> (bool, u32) {
    if length >= size { (false, length.saturating_add(1)) } else { (true, length) }
}

/// 現在のディレクトリの名前を読む。
///
/// # 契約
/// - 拒む: `write_directory` と `current_name` の拒むものなら `Unsupported`
/// - 後: `write_directory` で現在のディレクトリの名前を書く @test(sake::guests curdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_current_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (size, buffer): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetCurrentDirectoryA";
    let name = current_name(&ctx.dll().current_dir, ctx.core().code_page).map_err(|error| match error {
        PathError::Unsupported(case) => unsupported(API, case),
        PathError::Guest(_) => state("現在のディレクトリの名前の誤り"),
    })?;
    write_directory(ctx, API, Out { buffer, size }, &name)
}

/// Windows のディレクトリの名前を読む。
///
/// # 契約
/// - 拒む: `write_directory` の拒むものなら `Unsupported`
/// - 後: `write_directory` で `C:\\Windows` を書く @test(sake::guests windir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_windows_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, size): (u32, u32)) -> Result<Reply, End> {
    write_system_name(ctx, "GetWindowsDirectoryA", &[WINDOWS], Out { buffer, size })
}

/// GetTempPathA が順に読む環境変数 (Windows 実機 guest/temppath.golden: TMP、無ければ TEMP、無ければ USERPROFILE)。
const TEMP_VARIABLES: [&[u8]; 3] = [b"TMP", b"TEMP", b"USERPROFILE"];

/// 一時のディレクトリの名前。
///
/// # 契約
/// - 拒む: 空の値、[`full_name`] の拒む値なら `Unsupported`。`write_directory` の拒むもの
/// - 後: TMP・TEMP・USERPROFILE の順に最初にある変数の値の完全な名前 (区切りを `\\` にし、名前の書いたドライブの文字を保つ)、どれも無ければ Windows のディレクトリの名前に、区切りで終わらなければ `\\` を足して `write_directory` で書く。存在しないディレクトリでもそのまま。最後のエラーは変えない (guest/temppath.golden) @test(sake::guests temppath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_temp_path_a(ctx: &mut Ctx<'_, '_, Kernel32>, (size, buffer): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTempPathA";
    let code_page = ctx.core().code_page;
    let found = TEMP_VARIABLES.into_iter().find_map(|name| ctx.dll().environment.value(name)).map(<[u8]>::to_vec);
    let mut name = match found {
        Some(value) if value.is_empty() => return Err(unsupported(API, Kernel32Case::TempPathEmptyValue)),
        Some(value) => match full_name(&value, code_page, &ctx.dll().current_dir) {
            Ok(Some(full)) => full.bytes,
            Ok(None) => return Err(unsupported(API, Kernel32Case::TempPathInvalidName)),
            Err(error) => return Err(name_error(API, error)),
        },
        None => current_name(&HostPath::new(vec![Wtf8::from(WINDOWS)]), code_page).map_err(|error| name_error(API, error))?,
    };
    if name.last() != Some(&b'\\') {
        name.push(b'\\');
    }
    write_directory(ctx, API, Out { buffer, size }, &name)
}

/// DRIVE_NO_ROOT_DIR (根でない、または無いドライブ)。
const DRIVE_NO_ROOT_DIR: u32 = 1;
/// DRIVE_FIXED (sake の C: は固定のドライブ)。
const DRIVE_FIXED: u32 = 3;

/// ドライブの種類を答える。sake の機械のドライブは C: だけで、固定のドライブ。Windows 実機で測った答え
/// (guest/trialmisc.golden の drive.*): NULL・`\`・`C:`・`C:\`・`C:/`・`\\?\C:\` は DRIVE_FIXED、空の名前と
/// 無いドライブの根は DRIVE_NO_ROOT_DIR。区切りで終わる在るディレクトリは DRIVE_FIXED で最後のエラーを
/// ERROR_NOT_A_REPARSE_POINT にし、区切りで終わらない在るディレクトリは DRIVE_NO_ROOT_DIR。
///
/// # 契約
/// - 拒む: 名前が読めなければ例外。無いドライブの根でないパス、在るディレクトリでも根でもないパス、他の形 (相対・UNC) は `Unsupported`
/// - 後: 上の答え。ERROR_NOT_A_REPARSE_POINT の他は最後のエラーを変えない @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
fn get_drive_type_a(ctx: &mut Ctx<'_, '_, Kernel32>, (root,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GetDriveTypeA";
    let at = ctx.at();
    if root.get() == 0 {
        return Ok(Reply::Return(DRIVE_FIXED));
    }
    let text = match read_name(ctx.process(), ctx.env(), at, API, root.get())? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let text = text.strip_prefix(b"\\\\?\\").map_or(text.clone(), <[u8]>::to_vec);
    match drive_root(&text) {
        Root::Empty | Root::OtherDrive => Ok(Reply::Return(DRIVE_NO_ROOT_DIR)),
        Root::Fixed => Ok(Reply::Return(DRIVE_FIXED)),
        Root::Unmeasured => Err(unsupported(API, Kernel32Case::DriveTypeUnmeasuredPath)),
        Root::UnderC => {
            let separator = |byte: &u8| *byte == b'\\' || *byte == b'/';
            let path = match resolve(&text, ctx.core().code_page, &ctx.dll().current_dir) {
                Ok(path) => path,
                Err(PathError::Guest(_) | PathError::Unsupported(_)) => return Err(unsupported(API, Kernel32Case::DriveTypeUnmeasuredPath)),
            };
            match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
                Err(StorageError::IsDirectory) if text.last().is_some_and(separator) => ctx.fail(WinError::NOT_A_REPARSE_POINT, DRIVE_FIXED),
                Err(StorageError::IsDirectory) => Ok(Reply::Return(DRIVE_NO_ROOT_DIR)),
                Ok(opened) => {
                    ctx.env().host.close(opened.file);
                    Err(unsupported(API, Kernel32Case::DriveTypeUnmeasuredPath))
                }
                Err(StorageError::NotFound | StorageError::PathNotFound) => Err(unsupported(API, Kernel32Case::DriveTypeUnmeasuredPath)),
                Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
            }
        }
    }
}

/// GetDriveTypeA の名前 (`\\?\` を外したもの) の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    /// 空の名前 (DRIVE_NO_ROOT_DIR)。
    Empty,
    /// `\`・`C:`・`C:\`・`C:/` (DRIVE_FIXED)。
    Fixed,
    /// C: でないドライブの根 (DRIVE_NO_ROOT_DIR)。
    OtherDrive,
    /// C: の根の下のパス (在るディレクトリかを調べる)。
    UnderC,
    /// Windows で測っていない形。
    Unmeasured,
}

/// 名前の形を決める。
///
/// # 契約
/// - 後: 空は `Empty`、区切り一つは `Fixed`、ドライブの根は C: なら `Fixed` で他は `OtherDrive`、C: と区切りで始まる長い名前は `UnderC`、他は `Unmeasured` @test(sake::guests trialmisc::the_default_host_matches_windows) @kani(drive_root_forms)
///
/// 篩型で絞らない: 名前はゲストのバイトで、u8 の全ての値をとる
#[flux_rs::sig(fn(&[u8]) -> Root)]
fn drive_root(text: &[u8]) -> Root {
    let separator = |byte: &u8| *byte == b'\\' || *byte == b'/';
    let drive = match (text.first(), text.get(1)) {
        (Some(letter), Some(b':')) if letter.is_ascii_alphabetic() => Some(*letter),
        _ => None,
    };
    let tail = text.get(2..).unwrap_or_default();
    match (text, drive) {
        ([], _) => Root::Empty,
        ([only], None) if separator(only) => Root::Fixed,
        (_, Some(letter)) if tail.is_empty() || (tail.len() == 1 && tail.first().is_some_and(separator)) => {
            if letter.eq_ignore_ascii_case(&b'C') { Root::Fixed } else { Root::OtherDrive }
        }
        (_, Some(letter)) if letter.eq_ignore_ascii_case(&b'C') && tail.first().is_some_and(separator) => Root::UnderC,
        _ => Root::Unmeasured,
    }
}

#[cfg(kani)]
mod proofs;

/// システムのディレクトリの名前を読む。
///
/// # 契約
/// - 拒む: `write_directory` の拒むものなら `Unsupported`
/// - 後: `write_directory` で `C:\\Windows\\system32` を書く @test(sake::guests windir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_system_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (buffer, Capacity(size)): (Va, Capacity)) -> Result<Reply, End> {
    write_system_name(ctx, "GetSystemDirectoryA", &[WINDOWS, SYSTEM], Out { buffer: buffer.get(), size })
}

/// C: の根からの部分 `parts` のシステムのディレクトリの名前を書く。
///
/// # 契約
/// - 拒む: `write_directory` の拒むものなら `Unsupported`
/// - 後: `write_directory` で `C:\\` に `parts` を区切りで繋いだ名前を書く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, &[&str], Out) -> Result<Reply, End>)]
fn write_system_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, parts: &[&str], out: Out) -> Result<Reply, End> {
    let path = HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
    let name = current_name(&path, ctx.core().code_page).map_err(|error| match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => state("システムのディレクトリの名前の誤り"),
    })?;
    write_directory(ctx, api, out, &name)
}

/// 現在のディレクトリを移る (A 版)。
///
/// # 契約
/// - 拒む: `read_name` と `resolve` の拒む名前、文字にすると空になる名前と、`move_to` の拒むもの
/// - 後: 空の名前は ERROR_INVALID_NAME、使えない文字は ERROR_INVALID_NAME で FALSE。他は `move_to` (guest/curdir.golden の set.*・fail.*) @test(sake::guests curdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_current_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetCurrentDirectoryA";
    let text = match read_name(ctx.process(), ctx.env(), at, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.is_empty() {
        return ctx.fail(WinError::INVALID_NAME, FALSE);
    }
    let path = match resolve(&text, ctx.core().code_page, &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(WinError::PATH_NOT_FOUND)) => return Err(unsupported(API, Kernel32Case::NameEmptyAsText)),
        Err(PathError::Guest(error)) => return ctx.fail(error, FALSE),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    move_to(ctx, path)
}

/// 現在のディレクトリを移る (W 版)。A 版は名前を UTF-16 にしてからこれと同じに読む (`resolve_wide`)。
///
/// # 契約
/// - 拒む: `read_path_in` の拒む名前と、`move_to` の拒むもの
/// - 後: 空の名前は ERROR_INVALID_NAME、使えない文字は ERROR_INVALID_NAME で FALSE、読めない名前は access violation。他は `move_to` (guest/curdirw.golden) @test(sake::guests curdirw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_current_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    let path = match read_path_in(ctx, "SetCurrentDirectoryW", name, Chars::Wide)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(wide_directory_error(error), FALSE),
        Named::Raise(reply) => return Ok(reply),
    };
    move_to(ctx, path)
}

/// SetCurrentDirectoryW が名前の誤り `error` (`resolve_wide` の拒んだもの) で返すエラー。
///
/// # 契約
/// - 後: `resolve_wide` の PATH_NOT_FOUND (空の名前だけ) は ERROR_INVALID_NAME、他はそのまま (guest/curdirw.golden の empty) @kani(folders_wide_errors) @test(sake::guests curdirw::the_default_host_matches_windows)
///
/// 篩型で絞らない: エラーはどの値でも (写すだけ)
#[flux_rs::spec(fn(WinError) -> WinError)]
const fn wide_directory_error(error: WinError) -> WinError {
    if error.0 == WinError::PATH_NOT_FOUND.0 { WinError::INVALID_NAME } else { error }
}

/// 現在のディレクトリを `path` へ移る。
///
/// # 契約
/// - 拒む: 無い・途中が無い・ディレクトリである以外の記憶域の失敗なら `End`
/// - 後: ディレクトリ (根を含む) なら現在のディレクトリをその道筋 (名前の綴りのまま) にして TRUE、最後のエラーは変えない。ファイルなら ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で FALSE (現在のディレクトリは変えない) @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests curdirw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 道筋はどの名前でも (記憶域に問うだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, HostPath) -> Result<Reply, End>)]
fn move_to(ctx: &mut Ctx<'_, '_, Kernel32>, path: HostPath) -> Result<Reply, End> {
    if !path.parts().is_empty() {
        match ctx.env().host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
            Err(StorageError::IsDirectory) => {}
            Ok(opened) => {
                ctx.env().host.close(opened.file);
                return ctx.fail(WinError::DIRECTORY, FALSE);
            }
            Err(StorageError::NotFound) => return ctx.fail(WinError::FILE_NOT_FOUND, FALSE),
            Err(StorageError::PathNotFound) => return ctx.fail(WinError::PATH_NOT_FOUND, FALSE),
            Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
        }
    }
    ctx.dll_mut().current_dir = path;
    Ok(Reply::Return(TRUE))
}

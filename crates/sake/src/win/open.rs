//! ファイルを開く (kernel32 の `CreateFileA`・`CreateFileW`)。開いたファイルは [`crate::svc::files::Files`] の表と
//! ハンドルに登録する (読み書きは [`super::api`] の ReadFile・WriteFile)。

use kome::Resource;

use super::api::{Api, At, api, unsupported};
use super::error::{INVALID_HANDLE_VALUE, WinError};
use super::folders::{Chars, Named, read_path_in};
use super::handles::Object;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::host::{Create, OpenHow, StorageError};
use crate::svc::files::Share;

/// ファイルを開く関数。
pub static APIS: [Api; 2] = [
    api!("kernel32", "CreateFileA", create_file_a, 7),
    api!("kernel32", "CreateFileW", create_file_w, 7),
];

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const FILE_SHARE_DELETE: u32 = 0x4;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const CREATE_NEW: u32 = 1;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const OPEN_ALWAYS: u32 = 4;
const TRUNCATE_EXISTING: u32 = 5;

/// 開き方の指定 (`dwCreationDisposition`) を記憶域の開き方にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: CREATE_NEW・CREATE_ALWAYS・OPEN_EXISTING・OPEN_ALWAYS・TRUNCATE_EXISTING 以外なら `None` @test(every_disposition_has_one_meaning)
/// - 後: 記憶域の作り方と切り詰めるか @test(every_disposition_has_one_meaning)
fn disposition(value: u32) -> Option<(Create, bool)> {
    match value {
        CREATE_NEW => Some((Create::New, false)),
        CREATE_ALWAYS => Some((Create::IfMissing, true)),
        OPEN_EXISTING => Some((Create::Never, false)),
        OPEN_ALWAYS => Some((Create::IfMissing, false)),
        TRUNCATE_EXISTING => Some((Create::Never, true)),
        _ => None,
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `create_file` の拒むもの
/// - 後: `create_file` の答え (名前は既定の ANSI コードページ)
/// - 変える: env, win.files, win.handles
/// - 失敗: 変えうる env, win.files, win.handles — `create_file` の失敗
fn create_file_a(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 7]) -> Result<Reply, End> {
    create_file(win, env, at, "CreateFileA", Chars::Ansi, args)
}

/// # 契約
/// - 前: なし
/// - 拒む: CreateFileA と同じ (名前は UTF-16。対にならないサロゲートも)
/// - 後: CreateFileA と同じ @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env, win.files, win.handles
/// - 失敗: 変えうる env, win.files, win.handles — CreateFileA と同じ
fn create_file_w(win: &mut Windows, env: &mut Env<'_>, at: At, args: [u32; 7]) -> Result<Reply, End> {
    create_file(win, env, at, "CreateFileW", Chars::Wide, args)
}

/// A 版か W 版の CreateFile。
///
/// # 契約
/// - 前: なし
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、テンプレート、FILE_ATTRIBUTE_NORMAL 以外、GENERIC_READ・GENERIC_WRITE 以外、FILE_SHARE_* 以外、GENERIC_WRITE の無い TRUNCATE_EXISTING、`read_path_in` の拒む名前なら `End`。記憶域の失敗は `Host`、ハンドルが尽きれば `Limit`
/// - 後: SECURITY_ATTRIBUTES は NULL と同じに扱う (guest/filesec.golden)。不正な開き方・道筋・共有の衝突・開けない記憶域の答えは Windows と同じ最後のエラーで INVALID_HANDLE_VALUE。名前を読めなければ access violation。他はファイルを開いて表とハンドルに登録し、前からあれば ERROR_ALREADY_EXISTS (CREATE_ALWAYS・OPEN_ALWAYS)、他は 0 を最後のエラーにしてハンドルを返す @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env, win.files, win.handles
/// - 失敗: 変えうる env, win.files, win.handles — 記憶域で開いた後でハンドルが尽きれば閉じてから止まる。最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、共有の衝突を確かめてから記憶域で開き、表に登録してからハンドルを作る
fn create_file(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, chars: Chars, [name, access, share, security, how, flags, template]: [u32; 7]) -> Result<Reply, End> {
    if security != 0 {
        super::security::attributes(win, env, api, security)?;
    }
    if template != 0 {
        return Err(unsupported(api, "テンプレートのファイル"));
    }
    if flags != 0 && flags != FILE_ATTRIBUTE_NORMAL {
        return Err(unsupported(api, "FILE_ATTRIBUTE_NORMAL 以外の属性とフラグ"));
    }
    if access == 0 || access & !(GENERIC_READ | GENERIC_WRITE) != 0 {
        return Err(unsupported(api, "GENERIC_READ と GENERIC_WRITE 以外のアクセス"));
    }
    if share & !(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) != 0 {
        return Err(unsupported(api, "FILE_SHARE_* 以外の共有の指定"));
    }
    let (read, write) = (access & GENERIC_READ != 0, access & GENERIC_WRITE != 0);
    let Some((create, truncate)) = disposition(how) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE);
    };
    if how == TRUNCATE_EXISTING && !write {
        return Err(unsupported(api, "GENERIC_WRITE の無い TRUNCATE_EXISTING"));
    }
    let path = match read_path_in(win, env, at, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return win.fail(env, at.thread, error, INVALID_HANDLE_VALUE),
        Named::Raise(reply) => return Ok(reply),
    };
    // 実機は最後の部分が DOS のデバイスの名前ならデバイスを開く (membad プローブの cf.nul/con/com1) —
    // 読めば終端・書けば捨てる。ディレクトリの中身とは無関係に開ける。拡張子のある名前
    // (nul.txt・lpt9.txt) はデバイスに行かず普通のファイル (devprobe プローブ — 書いたバイトが読み返せる)。
    if let Some(last) = path.parts().last()
        && super::path::is_device(last)
    {
        let Some(handle) = win.handles.insert(Object::Device) else {
            return Err(End::Limit(Resource::HostMemory));
        };
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
        return Ok(Reply::Return(handle.0));
    }
    let folded = path.folded();
    let share = Share { read: share & FILE_SHARE_READ != 0, write: share & FILE_SHARE_WRITE != 0, delete: share & FILE_SHARE_DELETE != 0 };
    if win.files.conflicts(&folded, read, write, share) {
        return win.fail(env, at.thread, WinError::SHARING_VIOLATION, INVALID_HANDLE_VALUE);
    }
    let opened = match env.host.open(&path, OpenHow { read, write, create, truncate }) {
        Ok(opened) => opened,
        Err(error) => {
            let error = match error {
                StorageError::NotFound => WinError::FILE_NOT_FOUND,
                StorageError::PathNotFound => WinError::PATH_NOT_FOUND,
                StorageError::AccessDenied | StorageError::IsDirectory => WinError::ACCESS_DENIED,
                StorageError::AlreadyExists => WinError::FILE_EXISTS,
                StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => return Err(End::Host(error)),
            };
            return win.fail(env, at.thread, error, INVALID_HANDLE_VALUE);
        }
    };
    let key = win.files.insert(opened.file, folded, read, write, share, opened.len);
    let Some(handle) = win.handles.insert(Object::File(key)) else {
        win.files.close(key, env.host);
        return Err(End::Limit(Resource::HostMemory));
    };
    let reopened = opened.existed && (how == CREATE_ALWAYS || how == OPEN_ALWAYS);
    let error = if reopened { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    win.set_last_error(env, at.thread, error)?;
    Ok(Reply::Return(handle.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_disposition_has_one_meaning() {
        for value in 0..16 {
            let expected = match value {
                1 => Some((Create::New, false)),
                2 => Some((Create::IfMissing, true)),
                3 => Some((Create::Never, false)),
                4 => Some((Create::IfMissing, false)),
                5 => Some((Create::Never, true)),
                _ => None,
            };
            assert_eq!(disposition(value), expected, "{value}");
        }
    }
}

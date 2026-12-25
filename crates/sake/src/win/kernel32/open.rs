//! ファイルを開く (kernel32 の `CreateFileA`・`CreateFileW`)。開いたファイルは [`crate::svc::files::Files`] の表と
//! ハンドルに登録する (読み書きは [`crate::win::api`] の ReadFile・WriteFile)。

#[cfg(kani)]
mod proofs;

use crate::guest::Va;
use crate::win::args::{AccessMask, Flags, Number};
use crate::win::cases::Kernel32Case;
use crate::win::handles::Handle;
use kome::Resource;

use crate::win::api::{Api, api, unsupported};
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::kernel32::mapping::{USER_MAPPED_FILE, held};
use crate::win::kernel32::folders::{Chars, Named, read_name, read_path_in};
use crate::win::kernel32::look::length_of;
use crate::win::kernel32::path::absent_device;
use crate::win::handles::Object;
use crate::win::Reply;
use crate::end::End;
use crate::host::{Create, OpenHow, StorageError};
use crate::svc::attributes::{self, Attributes, Marks};
use crate::svc::files::Share;
use crate::svc::stamps::{Entry, Pinned};
use crate::win::ctx::Ctx;
use crate::svc::watches::Kinds;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::kernel32::stat::file_time;

/// ファイルを開く関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CreateFileA", create_file_a),
    api!(Kernel32, "CreateFileW", create_file_w),
];

pub(super) const GENERIC_READ: u32 = 0x8000_0000;
pub(super) const GENERIC_WRITE: u32 = 0x4000_0000;
/// FILE_GENERIC_READ (まとめた読む権利)。
const FILE_GENERIC_READ: u32 = 0x0012_0089;
/// FILE_GENERIC_WRITE: GENERIC_WRITE を開いた後の権利で書いたもの (Unity 5.6 が渡す。guest/filegeneric.golden)。
const FILE_GENERIC_WRITE: u32 = 0x0012_0116;
/// FILE_GENERIC_READ | FILE_GENERIC_WRITE (Unity 5.6 が記録のファイルを作る。guest/filegeneric.golden)。
const FILE_GENERIC_BOTH: u32 = 0x0012_019F;
pub(super) const FILE_SHARE_READ: u32 = 0x1;
pub(super) const FILE_SHARE_WRITE: u32 = 0x2;
const FILE_SHARE_DELETE: u32 = 0x4;
/// 作るときに渡せると測った属性 (guest/fileattr.golden の create.*。READONLY・HIDDEN・SYSTEM・TEMPORARY・OFFLINE は
/// 作ったファイルに残り、ARCHIVE・NORMAL・NOT_CONTENT_INDEXED・DIRECTORY・COMPRESSED・DEVICE は残らない)。
const CREATE_ATTRIBUTES: u32 = 0x1 | 0x2 | 0x4 | 0x10 | 0x20 | 0x40 | 0x80 | 0x100 | 0x800 | 0x1000 | 0x2000;
/// FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS: 読み方の手掛かりで、開き方と読み書きの答えを変えない
/// (guest/sysmisc.golden の hint.*)。
const ACCESS_HINTS: u32 = 0x0800_0000 | 0x1000_0000;
/// FILE_FLAG_WRITE_THROUGH: 書いたバイトが記憶域へ届いてから WriteFile が戻る。sake の WriteFile はいつも記憶域の書き込みが済むのを
/// 待って戻るので、開き方と読み書きの答えを変えない (guest/writethru.golden)。
const WRITE_THROUGH: u32 = 0x8000_0000;
/// FILE_FLAG_OVERLAPPED: 読み書きの位置を OVERLAPPED で渡す ([`super::overlapped`])。
const OVERLAPPED: u32 = 0x4000_0000;
const CREATE_NEW: u32 = 1;
pub(super) const CREATE_ALWAYS: u32 = 2;
pub(super) const OPEN_EXISTING: u32 = 3;
/// 無いデバイスを開いて測った権利 (読み書き・読むだけ・0)。
const DEVICE_ACCESS: [u32; 3] = [GENERIC_READ | GENERIC_WRITE, GENERIC_READ, 0];
/// 無いデバイスを開いて測った共有 (読み書き・読み込みだけ)。
const DEVICE_SHARES: [u32; 2] = [FILE_SHARE_READ | FILE_SHARE_WRITE, FILE_SHARE_READ];
const OPEN_ALWAYS: u32 = 4;
const TRUNCATE_EXISTING: u32 = 5;

/// 開き方の指定 (`dwCreationDisposition`) を記憶域の開き方にする。
///
/// # 契約
/// - 拒む: CREATE_NEW・CREATE_ALWAYS・OPEN_EXISTING・OPEN_ALWAYS・TRUNCATE_EXISTING 以外なら `None` @test(every_disposition_has_one_meaning)
/// - 後: 記憶域の作り方と切り詰めるか @test(every_disposition_has_one_meaning)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
const fn disposition(value: u32) -> Option<(Create, bool)> {
    match value {
        CREATE_NEW => Some((Create::New, false)),
        CREATE_ALWAYS => Some((Create::IfMissing, true)),
        OPEN_EXISTING => Some((Create::Never, false)),
        OPEN_ALWAYS => Some((Create::IfMissing, false)),
        TRUNCATE_EXISTING => Some((Create::Never, true)),
        _ => None,
    }
}

/// `create_file` の答え (名前は既定の ANSI コードページ)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End>)]
fn create_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End> {
    create_file(ctx, "CreateFileA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: CreateFileA と同じ (名前は UTF-16。対にならないサロゲートも)
/// - 後: CreateFileA と同じ @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — CreateFileA と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End>)]
fn create_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End> {
    create_file(ctx, "CreateFileW", Chars::Wide, args)
}

/// CreateFile の属性と旗 `flags` が、測った属性と読み方の手掛かりだけか。
///
/// # 契約
/// - 後: `CREATE_ATTRIBUTES`・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED の他のビットが無ければ真 (ENCRYPTED などの属性と他の旗は偽) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests writethru::the_default_host_matches_windows) @kani(create_file_hint_flags)
/// - 変える: なし
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
const fn plain_attributes(flags: u32) -> bool {
    flags & !(CREATE_ATTRIBUTES | ACCESS_HINTS | WRITE_THROUGH | OVERLAPPED) == 0
}

/// 求めた権利 `access` で読めるか、書けるか。
///
/// # 契約
/// - 拒む: 0 と、GENERIC_READ・GENERIC_WRITE の組と、FILE_GENERIC_READ・FILE_GENERIC_WRITE の組の他は `None`
/// - 後: GENERIC_READ か FILE_GENERIC_READ があれば読め、GENERIC_WRITE か FILE_GENERIC_WRITE があれば書ける @test(sake::guests filegeneric::the_default_host_matches_windows) @test(sake::guests fileinfo::the_default_host_matches_windows) @kani(create_file_rights)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
const fn rights(access: u32) -> Option<(bool, bool)> {
    if access == FILE_GENERIC_READ {
        return Some((true, false));
    }
    if access == FILE_GENERIC_WRITE {
        return Some((false, true));
    }
    if access == FILE_GENERIC_BOTH {
        return Some((true, true));
    }
    if access == 0 || access & !(GENERIC_READ | GENERIC_WRITE) != 0 {
        return None;
    }
    Some((access & GENERIC_READ != 0, access & GENERIC_WRITE != 0))
}

/// 前からあるファイルの印 `marks` を、書くか (`write`)、開き方 `how` と属性 `flags` で開くと、属性のために拒まれるか。
///
/// # 契約
/// - 後: CREATE_NEW なら偽 (在ることを先に答える @test(sake::guests d3dfiles::the_default_host_matches_windows))。READONLY のファイルを書くか CREATE_ALWAYS・TRUNCATE_EXISTING で開くか、HIDDEN か SYSTEM のファイルをその属性を渡さずに CREATE_ALWAYS で開くなら真 (guest/fileattr.golden の attr.readonly.*・over.*) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(create_file_refuses_marked_files)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
const fn refused(marks: Option<Marks>, write: bool, how: u32, flags: u32) -> bool {
    let Some(Marks::File(marks)) = marks else {
        return false;
    };
    let replaces = how == CREATE_ALWAYS || how == TRUNCATE_EXISTING;
    (how != CREATE_NEW && marks.any(attributes::READONLY) && (write || replaces)) || (how == CREATE_ALWAYS && marks.any((attributes::HIDDEN | attributes::SYSTEM) & !flags))
}

/// 開いたファイルの新しい印。前に無かったファイルは渡した属性 `flags` で作った印、CREATE_ALWAYS で置き換えたファイルは
/// 前の印 `before` (覚えていなければ作った直後の印) にそれを足したもの、TRUNCATE_EXISTING で切り詰めたファイルは前の印に
/// ARCHIVE を足したもの、他は変えない (guest/fileattr.golden の create.*・over.*)。
///
/// # 契約
/// - 拒む: 前からあるファイルを CREATE_ALWAYS・TRUNCATE_EXISTING の他で開いたなら `None` (変えない)
/// - 後: 前に無ければ `Attributes::created(flags)`、CREATE_ALWAYS なら前の印の `recreated(flags)`、TRUNCATE_EXISTING なら前の印の `archived` @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows) @kani(create_file_replaces_attributes)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
const fn marks_after(before: Option<Marks>, existed: bool, how: u32, flags: u32) -> Option<Attributes> {
    if !existed {
        return Some(Attributes::created(flags));
    }
    let before = Marks::file_or(before, Attributes::FRESH_FILE);
    match how {
        CREATE_ALWAYS => Some(before.recreated(flags)),
        // 切り詰めたファイルは ARCHIVE を持つ (over.hidden.truncate_plain)。
        TRUNCATE_EXISTING => Some(before.archived()),
        _ => None,
    }
}

/// A 版か W 版の CreateFile。
///
/// # 契約
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、テンプレート、測った属性と読み方の手掛かり (FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS)・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED 以外、[`rights`] の拒む権利、FILE_SHARE_* 以外、GENERIC_WRITE の無い TRUNCATE_EXISTING、`read_path_in` の拒む名前なら `End`。記憶域の失敗は `Host`、ハンドルが尽きれば `Limit`
/// - 後: SECURITY_ATTRIBUTES の継承の印を作ったハンドルに付ける (他は NULL と同じ、guest/filesec.golden)。A 版で、共有の読み書きか読み込みだけと OPEN_EXISTING で読み書き・読むだけ・権利 0 で開く、無いと測ったデバイス (`\\\\.\\SICE` など) は INVALID_HANDLE_VALUE と ERROR_FILE_NOT_FOUND @test(sake::guests devopen::the_default_host_matches_windows) @test(sake::guests devshare::the_default_host_matches_windows)。読み取り専用のファイルを書くか置き換える、隠しかシステムのファイルをその属性を渡さずに CREATE_ALWAYS で開くなら ERROR_ACCESS_DENIED で INVALID_HANDLE_VALUE (共有の衝突より先、guest/fileattr.golden)。写像の残るファイルを CREATE_ALWAYS・TRUNCATE_EXISTING で開くなら ERROR_USER_MAPPED_FILE で INVALID_HANDLE_VALUE (guest/filemapro.golden)。不正な開き方・道筋・共有の衝突・開けない記憶域の答えは Windows と同じ最後のエラーで INVALID_HANDLE_VALUE。名前を読めなければ access violation。他はファイルを開いて表とハンドルに登録し、前からあれば ERROR_ALREADY_EXISTS (CREATE_ALWAYS・OPEN_ALWAYS)、他は 0 を最後のエラーにしてハンドルを返す @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域で開いた後でハンドルが尽きれば閉じてから止まる。最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、共有の衝突を確かめてから記憶域で開き、表に登録してからハンドルを作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End>)]
pub(super) fn create_file(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, access, share, security, how, flags, template): (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End> {
    let inherit = security.get() != 0 && crate::win::security::attributes(ctx.process(), ctx.env(), api, security.get())?;
    if template.0 != 0 {
        return Err(unsupported(api, Kernel32Case::TemplateFile));
    }
    if chars == Chars::Ansi
        && let Some(reply) = crate::win::kernel32::pipe::named::open(ctx, api, (name.get(), access.0, inherit, how.0, flags.0))?
    {
        return Ok(reply);
    }
    if !plain_attributes(flags.0) {
        return Err(unsupported(api, Kernel32Case::OtherFileAttributes));
    }
    if name.get() == 0 {
        return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE);
    }
    // 無いデバイスは、権利 0 でも開き方を確かめる前に ERROR_FILE_NOT_FOUND (guest/devopen.golden・guest/devshare.golden)。
    // 測ったのは A 版の読み書き・読むだけ・権利 0 を、共有の読み書きか読み込みだけと OPEN_EXISTING で開くとき。
    if chars == Chars::Ansi && how.0 == OPEN_EXISTING && DEVICE_SHARES.contains(&share.0) && DEVICE_ACCESS.contains(&access.0) {
        let at = ctx.at();
        match read_name(ctx.process(), ctx.env(), at, api, name.get())? {
            Ok(bytes) if absent_device(&bytes) => return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE),
            Ok(_) => {}
            Err(reply) => return Ok(reply),
        }
    }
    let Some((read, write)) = rights(access.0) else { return Err(unsupported(api, Kernel32Case::OtherAccess)) };
    if share.0 & !(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) != 0 {
        return Err(unsupported(api, Kernel32Case::OtherShareMode));
    }
    let Some((create, truncate)) = disposition(how.0) else {
        return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE);
    };
    if how.0 == TRUNCATE_EXISTING && !write {
        return Err(unsupported(api, Kernel32Case::TruncateWithoutWrite));
    }
    let path = match read_path_in(ctx, api, name.get(), chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, INVALID_HANDLE_VALUE),
        Named::Raise(reply) => return Ok(reply),
    };
    let folded = path.folded();
    let before = ctx.core().files.marks(&folded);
    if refused(before, write, how.0, flags.0) {
        return ctx.fail(WinError::ACCESS_DENIED, INVALID_HANDLE_VALUE);
    }
    let share = Share { read: share.0 & FILE_SHARE_READ != 0, write: share.0 & FILE_SHARE_WRITE != 0, delete: share.0 & FILE_SHARE_DELETE != 0 };
    if ctx.core().files.conflicts(&folded, read, write, share) {
        return ctx.fail(WinError::SHARING_VIOLATION, INVALID_HANDLE_VALUE);
    }
    // TRUNCATE_EXISTING は、もう空のファイルの時刻を動かさない (guest/filetimes.golden の truncate_existing)。
    let stamped = how.0 != TRUNCATE_EXISTING || length_of(ctx, &path) != Ok(0);
    // 写像の残るファイルは切り詰めない (guest/filemapro.golden の always・truncate)。
    if truncate && held(ctx, &folded).is_some() {
        return ctx.fail(USER_MAPPED_FILE, INVALID_HANDLE_VALUE);
    }
    let length = if truncate { notify::length_before(ctx, &path)? } else { None };
    let opened = match ctx.env().host.open(&path, OpenHow { read, write, create, truncate }) {
        Ok(opened) => opened,
        Err(error) => {
            let error = match error {
                StorageError::NotFound => WinError::FILE_NOT_FOUND,
                StorageError::PathNotFound => WinError::PATH_NOT_FOUND,
                StorageError::AccessDenied | StorageError::IsDirectory => WinError::ACCESS_DENIED,
                StorageError::AlreadyExists => WinError::FILE_EXISTS,
                StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => return Err(End::Host(error)),
            };
            return ctx.fail(error, INVALID_HANDLE_VALUE);
        }
    };
    if let Some(marks) = marks_after(before, opened.existed, how.0, flags.0) {
        ctx.parts().1.files.mark(folded.clone(), Marks::File(marks));
        let (_, core, env) = ctx.parts();
        if !opened.existed {
            notify::created(core, env, &folded, Kinds::FILE_NAME, Kinds::NONE)?;
        } else if let Some(length) = length {
            let kinds = if how.0 == CREATE_ALWAYS {
                notify::emptied(length)
            } else {
                // 空のファイルの切り詰めは何も変えない (guest/chgkinds.golden の open.truncate.empty・open.truncate)。
                let archived = marks != Marks::file_or(before, Attributes::FRESH_FILE);
                Kinds::SIZE.with(Kinds::LAST_WRITE).when(length > 0).with(Kinds::ATTRIBUTES.when(archived))
            };
            notify::changed(core, env, &folded, kinds)?;
        }
    }
    if stamped && (!opened.existed || truncate) {
        // 作ったか切り詰めたファイルの時刻は今 (CREATE_ALWAYS は前の作った時刻を残す、guest/filetimes.golden)。
        let now = file_time(ctx);
        let stamps = ctx.parts().1.files.stamps();
        if opened.existed {
            stamps.wrote(&folded, now, Pinned::default());
        } else {
            stamps.born(folded.clone(), Entry::File, now);
        }
    }
    let key = ctx.parts().1.files.insert(opened.file, folded, read, write, share, opened.len);
    let Some(handle) = ctx.parts().1.handles.insert(Object::File(key)) else {
        let (_, core, env) = ctx.parts();
        core.files.finish_reading(key, 0, env.host);
        return Err(End::Limit(Resource::HostMemory));
    };
    if flags.0 & OVERLAPPED != 0 {
        super::overlapped::opened(ctx, key)?;
    }
    ctx.parts().1.handles.set_inherited(handle, inherit);
    let reopened = opened.existed && (how.0 == CREATE_ALWAYS || how.0 == OPEN_ALWAYS);
    let error = if reopened { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    ctx.set_last_error(error)?;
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

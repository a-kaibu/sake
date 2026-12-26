//! ファイルを開く (kernel32 の `CreateFileA`・`CreateFileW`)。開いたファイルは [`crate::svc::files::Files`] の表と
//! ハンドルに登録する (読み書きは [`crate::win::api`] の ReadFile・WriteFile)。

#[cfg(kani)]
mod proofs;

use crate::win::kernel32::look::{marks_of_name, obstacle_at};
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
use crate::svc::files::{Access, FileKey, Obstacle, Opening, SecurityRights, Share};
use crate::host::{FileToken, FoldedPath};
use crate::svc::stamps::{Entry, Pinned};
use crate::win::ctx::Ctx;
use crate::svc::watches::Kinds;
use crate::win::kernel32::{Kernel32, notify, secured};
use sake_advapi32_core::inherit::{Node, Opened};
use crate::win::kernel32::stat::file_time;

/// ファイルを開く関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "CreateFile2", create_file_2),
    api!(Kernel32, "CreateFileA", create_file_a),
    api!(Kernel32, "CreateFileW", create_file_w),
];

/// 読む権利をまとめて求める。
pub const GENERIC_READ: u32 = 0x8000_0000;
/// 書く権利をまとめて求める。
pub const GENERIC_WRITE: u32 = 0x4000_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const FILE_READ_DATA: u32 = 0x1;
const FILE_WRITE_DATA: u32 = 0x2;
const FILE_APPEND_DATA: u32 = 0x4;
const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
const DELETE: u32 = 0x1_0000;
const READ_CONTROL: u32 = 0x2_0000;
const WRITE_DAC: u32 = 0x4_0000;
const WRITE_OWNER: u32 = 0x8_0000;
/// 開き方の答えを変えない権利: 拡張属性の読み書き、属性を読む (CreateFile はいつも足す)、記述子を読む、待つ (同じく足す)。
const SILENT_RIGHTS: u32 = 0x8 | 0x10 | 0x80 | 0x2_0000 | 0x10_0000;
/// 他が読むのを許す。
pub const FILE_SHARE_READ: u32 = 0x1;
/// 他が書くのを許す。
pub const FILE_SHARE_WRITE: u32 = 0x2;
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
/// FILE_FLAG_BACKUP_SEMANTICS: ディレクトリを開くための旗。ディレクトリでないファイルの開き方と読み書きの答えは変えない
/// (guest/backupsem.golden)。
const BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// 再解析点そのものを開く旗。sake のファイルに再解析点は無いので、開く先は変わらない (guest/reparse.golden)。
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// FILE_FLAG_DELETE_ON_CLOSE: 最後のハンドルを閉じるとファイルが消える (guest/closedel.golden)。
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
const CREATE_NEW: u32 = 1;
/// 有れば空にし、無ければ作る。
pub const CREATE_ALWAYS: u32 = 2;
/// 有るものだけを開く。
pub const OPEN_EXISTING: u32 = 3;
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

/// CREATEFILE2_EXTENDED_PARAMETERS のバイト数。これより小さい大きさを言う引数は断る (guest/create2.golden の size)。
const EXTENDED_SIZE: u32 = 24;

/// `CreateFile2(名前, 権利, 共有, 開き方, 余分の引数)`。余分の引数 (CREATEFILE2_EXTENDED_PARAMETERS、NULL なら無し) の属性と旗を
/// 一つにし、CreateFileW と同じに開く。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, AccessMask, Flags, Number, Va)) -> Result<Reply, End>)]
fn create_file_2(ctx: &mut Ctx<'_, '_, Kernel32>, (name, access, share, how, extended): (Va, AccessMask, Flags, Number, Va)) -> Result<Reply, End> {
    let [size, attributes, flags, _quality, security, template] = if extended.get() == 0 {
        [EXTENDED_SIZE, 0, 0, 0, 0, 0]
    } else {
        match ctx.read_or_raise::<[u32; 6]>(extended)? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        }
    };
    if size < EXTENDED_SIZE {
        return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE);
    }
    create_file(ctx, "CreateFile2", Chars::Wide, (name, access, share, Va::new(security), how, Flags(attributes | flags), Handle(template)))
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
/// - 後: `CREATE_ATTRIBUTES`・FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED・FILE_FLAG_BACKUP_SEMANTICS・FILE_FLAG_DELETE_ON_CLOSE・FILE_FLAG_OPEN_REPARSE_POINT の他のビットが無ければ真 (ENCRYPTED などの属性と他の旗は偽) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests writethru::the_default_host_matches_windows) @test(sake::guests reparse::the_default_host_matches_windows) @kani(create_file_hint_flags)
/// - 変える: なし
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
const fn plain_attributes(flags: u32) -> bool {
    flags & !(CREATE_ATTRIBUTES | ACCESS_HINTS | WRITE_THROUGH | OVERLAPPED | BACKUP_SEMANTICS | DELETE_ON_CLOSE | OPEN_REPARSE_POINT) == 0
}

/// 求めた権利 `access` のアクセス。`vanishes` (FILE_FLAG_DELETE_ON_CLOSE) なら消す権利を足す。
///
/// # 契約
/// - 拒む: 測っていない権利は `None`: 書く位置を選べない FILE_APPEND_DATA だけのもの、実行・中のものを消す・許される限りの権利
/// - 後: GENERIC_READ・FILE_READ_DATA なら読め、GENERIC_WRITE・FILE_WRITE_DATA なら書け、DELETE か `vanishes` なら消せ、GENERIC_WRITE・FILE_WRITE_ATTRIBUTES なら属性と時刻を変えられる。GENERIC_ALL は全て。READ_CONTROL か GENERIC_READ・WRITE・ALL なら記述子を読め、WRITE_DAC・WRITE_OWNER は GENERIC_ALL か名指しで持つ (guest/handlesec.golden の access) @test(sake::guests handlesec::the_default_host_matches_windows) @test(sake::guests fileinfo::the_default_host_matches_windows) @test(sake::guests filerights::the_default_host_matches_windows) @kani(create_file_rights)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
const fn rights(AccessMask(access): AccessMask, vanishes: bool) -> Option<Access> {
    const KNOWN: u32 = GENERIC_READ | GENERIC_WRITE | GENERIC_ALL | FILE_READ_DATA | FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_ATTRIBUTES | DELETE | SILENT_RIGHTS | WRITE_DAC | WRITE_OWNER;
    let write = access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_DATA) != 0;
    if access & !KNOWN != 0 || (access & FILE_APPEND_DATA != 0 && !write) {
        return None;
    }
    Some(Access {
        read: access & (GENERIC_READ | GENERIC_ALL | FILE_READ_DATA) != 0,
        write,
        delete: vanishes || access & (GENERIC_ALL | DELETE) != 0,
        attributes: access & (GENERIC_WRITE | GENERIC_ALL | FILE_WRITE_ATTRIBUTES) != 0,
        security: SecurityRights {
            read_control: access & (READ_CONTROL | GENERIC_READ | GENERIC_WRITE | GENERIC_ALL) != 0,
            write_dac: access & (WRITE_DAC | GENERIC_ALL) != 0,
            write_owner: access & (WRITE_OWNER | GENERIC_ALL) != 0,
        },
    })
}

/// 開けない訳 `obstacle` の最後のエラー。
///
/// # 契約
/// - 後: 共有の衝突は ERROR_SHARING_VIOLATION、消えるのを待つファイルは ERROR_ACCESS_DENIED @test(sake::guests closedel::the_default_host_matches_windows) @kani(create_file_obstacles)
pub(super) const fn obstacle_error(obstacle: Obstacle) -> WinError {
    match obstacle {
        Obstacle::Sharing => WinError::SHARING_VIOLATION,
        Obstacle::Vanishing => WinError::ACCESS_DENIED,
    }
}

/// ディレクトリ `path` のハンドルを作る。
///
/// # 契約
/// - 拒む: 閉じると消える開き方は `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 開いたディレクトリを覚えてハンドルを返し、最後のエラーは OPEN_ALWAYS なら ERROR_ALREADY_EXISTS、他は 0 @test(sake::guests dirhandle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn directory_handle(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: FoldedPath, opening: Opening, how: u32) -> Result<Reply, End> {
    if opening.vanishes {
        return Err(unsupported(api, Kernel32Case::DirectoryHandle));
    }
    let key = ctx.parts().1.files.open_directory(path, opening);
    let handle = ctx.parts().1.handles.insert(Object::Directory(key)).ok_or(End::Limit(Resource::HostMemory))?;
    ctx.set_last_error(if how == OPEN_ALWAYS { WinError::ALREADY_EXISTS } else { WinError::SUCCESS })?;
    Ok(Reply::Return(handle.0))
}

/// 閉じると消えるファイルとして、属性 `flags` と開き方 `how` で開くと、読み取り専用のために拒まれるか。`marks` は前からあるファイルの印、
/// `missing` はファイルが無いか。
///
/// # 契約
/// - 後: 前からあるファイルが READONLY を持つか、無いファイルを READONLY を渡して作るなら真。在るファイルは渡した属性を見ない (CREATE_ALWAYS で置き換えても開ける、guest/closedel.golden の over.how=2)。CREATE_NEW で在るファイルは、在ることを先に答えるので偽 @test(sake::guests closedel::the_default_host_matches_windows) @kani(create_file_vanishing_readonly)
///
/// 篩型で絞らない: 開き方と旗はどの値でも (比べるだけ)
const fn undeletable(marks: Option<Marks>, missing: bool, how: u32, flags: u32) -> bool {
    let makes = missing && how != OPEN_EXISTING && how != TRUNCATE_EXISTING;
    let guarded = !missing && how != CREATE_NEW && matches!(marks, Some(Marks::File(marks)) if marks.any(attributes::READONLY));
    guarded || (makes && flags & attributes::READONLY != 0)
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

/// 記憶域で開いたファイル `file` を表に登録して、指すハンドルを作る。ハンドルと表の鍵を返す。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば、登録したファイルを閉じて `Limit`
/// - 後: 新しいハンドルが `opening` で開いたファイルを指す @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests copyex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ホストのファイルを閉じてから止まる
pub(super) fn register(ctx: &mut Ctx<'_, '_, Kernel32>, file: FileToken, path: FoldedPath, opening: Opening, len: u64) -> Result<(Handle, FileKey), End> {
    let key = ctx.parts().1.files.insert(file, path, opening, len);
    let Some(handle) = ctx.parts().1.handles.insert(Object::File(key)) else {
        let (_, core, env) = ctx.parts();
        core.files.finish_reading(key, 0, env.host);
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok((handle, key))
}

/// A 版か W 版の CreateFile。
///
/// # 契約
/// - 拒む: `security::attributes` が拒む SECURITY_ATTRIBUTES、テンプレート、測った属性と読み方の手掛かり (FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS)・FILE_FLAG_WRITE_THROUGH・FILE_FLAG_OVERLAPPED・FILE_FLAG_DELETE_ON_CLOSE 以外、[`rights`] の拒む権利、FILE_SHARE_* 以外、書けない TRUNCATE_EXISTING、`read_path_in` の拒む名前なら `End`。記憶域の失敗は `Host`、ハンドルが尽きれば `Limit`
/// - 後: SECURITY_ATTRIBUTES の継承の印を作ったハンドルに付ける (他は NULL と同じ、guest/filesec.golden)。A 版で、共有の読み書きか読み込みだけと OPEN_EXISTING で読み書き・読むだけ・権利 0 で開く、無いと測ったデバイス (`\\\\.\\SICE` など) は INVALID_HANDLE_VALUE と ERROR_FILE_NOT_FOUND @test(sake::guests devopen::the_default_host_matches_windows) @test(sake::guests devshare::the_default_host_matches_windows)。読み取り専用のファイルを書くか置き換える、隠しかシステムのファイルをその属性を渡さずに CREATE_ALWAYS で開くなら ERROR_ACCESS_DENIED で INVALID_HANDLE_VALUE (共有の衝突より先、guest/fileattr.golden)。写像の残るファイルを CREATE_ALWAYS・TRUNCATE_EXISTING で開くなら ERROR_USER_MAPPED_FILE で INVALID_HANDLE_VALUE (guest/filemapro.golden)。消えるのを待つファイルか、閉じると消えるファイルとして読み取り専用のものを開くか作るなら ERROR_ACCESS_DENIED で INVALID_HANDLE_VALUE @test(sake::guests closedel::the_default_host_matches_windows)。不正な開き方・道筋・共有の衝突・開けない記憶域の答えは Windows と同じ最後のエラーで INVALID_HANDLE_VALUE。名前を読めなければ access violation。他はファイルを開いて表とハンドルに登録し、前からあれば ERROR_ALREADY_EXISTS (CREATE_ALWAYS・OPEN_ALWAYS)、他は 0 を最後のエラーにしてハンドルを返す @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域で開いた後でハンドルが尽きれば閉じてから止まる。最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、共有の衝突を確かめてから記憶域で開き、表に登録してからハンドルを作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End>)]
pub fn create_file(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, access, share, security, how, flags, template): (Va, AccessMask, Flags, Va, Number, Flags, Handle)) -> Result<Reply, End> {
    let inherit = security.get() != 0 && crate::win::security::attributes(ctx.process(), ctx.env(), api, security.get())?;
    if template.0 != 0 {
        return Err(unsupported(api, Kernel32Case::TemplateFile));
    }
    if let Some(reply) = crate::win::kernel32::pipe::named::open(ctx, api, chars, (name, access, inherit, how, flags))? {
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
    let vanishes = flags.0 & DELETE_ON_CLOSE != 0;
    let desired = access.0;
    let Some(access) = rights(access, vanishes) else { return Err(unsupported(api, Kernel32Case::OtherAccess)) };
    if share.0 & !(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) != 0 {
        return Err(unsupported(api, Kernel32Case::OtherShareMode));
    }
    let Some((create, truncate)) = disposition(how.0) else {
        return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE);
    };
    if how.0 == TRUNCATE_EXISTING && !access.write {
        return Err(unsupported(api, Kernel32Case::TruncateWithoutWrite));
    }
    let path = match read_path_in(ctx, api, name.get(), chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, INVALID_HANDLE_VALUE),
        Named::Raise(reply) => return Ok(reply),
    };
    let folded = path.folded();
    let before = marks_of_name(ctx, &folded);
    if refused(before, access.write, how.0, flags.0) {
        return ctx.fail(WinError::ACCESS_DENIED, INVALID_HANDLE_VALUE);
    }
    if vanishes && undeletable(before, length_of(ctx, &path).is_err(), how.0, flags.0) {
        return ctx.fail(WinError::ACCESS_DENIED, INVALID_HANDLE_VALUE);
    }
    if ctx.core().files.secured() {
        let node = match length_of(ctx, &path) {
            Ok(_) => Some(Node::File),
            Err(StorageError::IsDirectory) => Some(Node::Folder),
            Err(_) => None,
        };
        if secured::refuses(ctx, &folded, node, Opened { desired, vanishes, truncates: truncate }).ok_or_else(|| unsupported(api, Kernel32Case::UnmeasuredSecurity))? {
            return ctx.fail(WinError::ACCESS_DENIED, INVALID_HANDLE_VALUE);
        }
    }
    let share = Share { read: share.0 & FILE_SHARE_READ != 0, write: share.0 & FILE_SHARE_WRITE != 0, delete: share.0 & FILE_SHARE_DELETE != 0 };
    let opening = Opening { access, share, vanishes };
    if let Some(obstacle) = obstacle_at(ctx, &folded, opening) {
        return ctx.fail(obstacle_error(obstacle), INVALID_HANDLE_VALUE);
    }
    // TRUNCATE_EXISTING は、もう空のファイルの時刻を動かさない (guest/filetimes.golden の truncate_existing)。
    let stamped = how.0 != TRUNCATE_EXISTING || length_of(ctx, &path) != Ok(0);
    // 写像の残るファイルは切り詰めない (guest/filemapro.golden の always・truncate)。
    if truncate && held(ctx, &folded).is_some() {
        return ctx.fail(USER_MAPPED_FILE, INVALID_HANDLE_VALUE);
    }
    let length = if truncate { notify::length_before(ctx, &path)? } else { None };
    let opened = match ctx.env().host.open(&path, OpenHow { read: opening.reads_host(), write: access.write, create, truncate }) {
        Ok(opened) => opened,
        // FILE_FLAG_BACKUP_SEMANTICS を付けると、開くか開くか作るならディレクトリのハンドルになり、
        // 作り直しは在ると答え、切り詰めは引数の誤りになる (guest/dirhandle.golden の how・truncate)。
        Err(StorageError::IsDirectory) if flags.0 & BACKUP_SEMANTICS != 0 => {
            let refused = match how.0 {
                OPEN_EXISTING | OPEN_ALWAYS => return directory_handle(ctx, api, folded, opening, how.0),
                TRUNCATE_EXISTING => WinError::INVALID_PARAMETER,
                _ => WinError::FILE_EXISTS,
            };
            return ctx.fail(refused, INVALID_HANDLE_VALUE);
        }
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
        let files = &mut ctx.parts().1.files;
        if opened.existed {
            files.wrote(&folded, now, Pinned::default());
        } else {
            files.born(folded.clone(), Entry::File, now);
        }
    }
    if opened.linked {
        // 前の実行で作られたリンクも、他の名前で開くか聞くときに見分けられるようにする。
        let (_, core, env) = ctx.parts();
        core.files.linked_file(&folded, opened.len, &mut *env.host);
    }
    let (handle, key) = register(ctx, opened.file, folded, opening, opened.len)?;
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

//! ファイルを移す・写す関数 (kernel32 の `MoveFileA`・`MoveFileExA`・`CopyFileA` と W 版)。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::folders::read_path_in`] で記憶域の道筋にし、移す・写すは
//! 記憶域 ([`crate::host::Namespace::relocate`]) に任せる。開いているファイルとの共有の判定と、記憶域の失敗を
//! Windows のエラーへ写す表は関数ごとに違う。規則は全て Windows 実機で測った (guest/movecopy.golden)。W 版は
//! 名前を UTF-16 で読む他は A 版と同じ (同じ列を W 版で動かした guest/movecopyw.golden)。

use sake_advapi32_core::inherit::Node;
use crate::win::kernel32::secured::{self, Doing};
use crate::win::kernel32::look::{marks_of_name, obstacle_at};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, FoldedPath, HostPath, Relocate, Relocation, StorageError};
use crate::svc::attributes::{self, Attributes, Marks};
use crate::svc::files::{Access, Opening, Share, Span, Usage};
use crate::svc::stamps::Entry;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Bool32, Flags};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::{Kernel32, notify};
use crate::win::kernel32::link::same_file;
use crate::win::kernel32::folders::{Chars, NAME_ONLY, Named, read_path_in};
use crate::win::kernel32::open::obstacle_error;
use crate::win::kernel32::look::{Kind, kind_of, length_of};
use crate::win::kernel32::mapping::{USER_MAPPED_FILE, follow_move, held, held_below};
use crate::win::kernel32::path::Ending;
use crate::win::kernel32::stat::file_time;

/// 関数の表。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "MoveFileA", move_file_a),
    api!(Kernel32, "MoveFileW", portable move_file_w),
    api!(Kernel32, "MoveFileExA", move_file_ex_a),
    api!(Kernel32, "MoveFileExW", portable move_file_ex_w),
    api!(Kernel32, "MoveFileWithProgressA", move_file_with_progress_a),
    api!(Kernel32, "MoveFileWithProgressW", move_file_with_progress_w),
    api!(Kernel32, "CopyFileA", copy_file_a),
    api!(Kernel32, "CopyFileW", portable copy_file_w),
];

/// MOVEFILE_REPLACE_EXISTING。
const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
/// MOVEFILE_COPY_ALLOWED (同じボリュームの中では効かない)。
const MOVEFILE_COPY_ALLOWED: u32 = 0x2;
/// MOVEFILE_WRITE_THROUGH (sake の記憶域は書いた時点で記憶域にある)。
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
/// MOVEFILE_CREATE_HARDLINK の上の、意味の無いビット (guest/movecopy.golden の ex.unknown_flag は無視して移す)。
const UNKNOWN_FLAG: u32 = 0x100;

/// MoveFileExA の旗が、先に在るファイルを置き換えるか。
///
/// # 契約
/// - 拒む: REPLACE_EXISTING・COPY_ALLOWED・WRITE_THROUGH・0x100 の外のビットを含めば `None`
/// - 後: REPLACE_EXISTING を含めば真 @kani(move_flags_replace) @test(sake::guests moveprogress::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (表を引くだけ)
const fn move_flags(flags: u32) -> Option<bool> {
    if flags & !(MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH | UNKNOWN_FLAG) != 0 {
        return None;
    }
    Some(flags & MOVEFILE_REPLACE_EXISTING != 0)
}

/// `to` が `from` の下 (`from` 自身を含めない) か。ディレクトリを自分の下へ移すのは ERROR_INVALID_PARAMETER (move.dir_into_itself)。
///
/// # 契約
/// - 後: `to` が `from` より長く `from` で始まるか @test(sake::guests movecopy::the_default_host_matches_windows)
fn into_itself(from: &FoldedPath, to: &FoldedPath) -> bool {
    to.parts().len() > from.parts().len() && to.parts().starts_with(from.parts())
}

/// 移すときの記憶域の失敗の Windows のエラー。
///
/// # 契約
/// - 拒む: 移すときに起きない失敗 (`NotEmpty`・`NotDirectory`) と `Failed` は `None`
/// - 後: 無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、先が在れば ERROR_ALREADY_EXISTS、置き換える先がディレクトリか拒まれれば ERROR_ACCESS_DENIED @kani(move_errors)
pub(super) const fn move_error(error: StorageError) -> Option<WinError> {
    match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::ALREADY_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    }
}

/// 写すときの記憶域の失敗の Windows のエラー。
///
/// # 契約
/// - 拒む: 写すときに起きない失敗 (`NotEmpty`・`NotDirectory`) と `Failed` は `None`
/// - 後: 無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、先が在れば ERROR_FILE_EXISTS、元か先がディレクトリか拒まれれば ERROR_ACCESS_DENIED @kani(copy_errors)
pub(super) const fn copy_error(error: StorageError) -> Option<WinError> {
    match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::FILE_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    }
}

/// 求めた操作。
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// 移す (MoveFileA・MoveFileExA)。
    Move {
        /// 先に在るファイルを置き換える。
        replace: bool,
    },
    /// 写す (CopyFileA)。
    Copy {
        /// 先が在れば写さない (bFailIfExists)。
        fail: bool,
    },
}

/// 読んだ二つの名前の道筋と、大文字と小文字の違いを除いた形。
pub struct Pair {
    /// 元の道筋。
    pub from: HostPath,
    /// 先の道筋。
    pub to: HostPath,
    /// 元の、大文字と小文字の違いを除いた形。
    pub folded_from: FoldedPath,
    /// 先の、大文字と小文字の違いを除いた形。
    pub folded_to: FoldedPath,
}

/// 文字の形 `chars` のゲストの名前 `from` と `to` を順に道筋にする。名前を読めないか拒むなら、その答え。
///
/// # 契約
/// - 拒む: `read_path_in` の拒むもの、名前の無い道筋 (根) は `api` の `Unsupported`
/// - 後: `from` から順に名前を読み、読めないか拒む名前はその答え (FALSE) @test(sake::guests movecopy::the_default_host_matches_windows) @test(sake::guests copyex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32) -> Result<Result<Pair, Reply>, End>)]
pub(super) fn read_pair(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, from: u32, to: u32) -> Result<Result<Pair, Reply>, End> {
    let read = |ctx: &mut Ctx<'_, '_, Kernel32>, name: u32| -> Result<Result<HostPath, Reply>, End> {
        match read_path_in(ctx, api, name, chars)? {
            Named::Path(path) if path.parts().is_empty() => Err(unsupported(api, Kernel32Case::PathWithoutName)),
            Named::Path(path) => Ok(Ok(path)),
            Named::Fail(error) => ctx.fail(error, FALSE).map(Err),
            Named::Raise(reply) => Ok(Err(reply)),
        }
    };
    let from = match read(ctx, from)? {
        Ok(path) => path,
        Err(reply) => return Ok(Err(reply)),
    };
    let to = match read(ctx, to)? {
        Ok(path) => path,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(Pair { folded_from: from.folded(), folded_to: to.folded(), from, to }))
}

/// 文字の形 `chars` のゲストの名前 `from` と `to` を道筋にして、`ask` の操作をする。名前を読めないか拒むなら、その答え。
///
/// # 契約
/// - 拒む: `read_pair`・`move_pair`・`copy_pair` の拒むもの
/// - 後: `from` から順に名前を読み、読めないか拒む名前はその答え (FALSE)。読めれば `move_pair` か `copy_pair` の答え @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32, u32, Ask) -> Result<Reply, End>)]
fn relocate(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, from: u32, to: u32, ask: Ask) -> Result<Reply, End> {
    let pair = match read_pair(ctx, api, chars, from, to)? {
        Ok(pair) => pair,
        Err(reply) => return Ok(reply),
    };
    match ask {
        Ask::Move { replace } => move_pair(ctx, api, &pair, replace),
        Ask::Copy { fail } => copy_pair(ctx, &pair, fail),
    }
}

/// # 契約
/// - 拒む: `relocate` の拒むもの
/// - 後: 旗 0 の MoveFileExA と同じ @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn move_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to): (Va, Va)) -> Result<Reply, End> {
    relocate(ctx, "MoveFileA", Chars::Ansi, from.get(), to.get(), Ask::Move { replace: false })
}

/// # 契約
/// - 拒む: MoveFileA と同じ
/// - 後: MoveFileA と同じ (名前は UTF-16) @test(sake::guests movecopyw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn move_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to): (Va, Va)) -> Result<Reply, End> {
    relocate(ctx, "MoveFileW", Chars::Wide, from.get(), to.get(), Ask::Move { replace: false })
}

/// A 版か W 版の MoveFileEx。
///
/// # 契約
/// - 拒む: 測っていない旗は `MoveFlagsUnmeasured`。`relocate` の拒むもの
/// - 後: REPLACE_EXISTING なら先に在るファイルを置き換えて `move_pair` で移す。COPY_ALLOWED・WRITE_THROUGH・0x100 は答えを変えない @test(sake::guests movecopy::the_default_host_matches_windows) @test(sake::guests movecopyw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Va, Flags)) -> Result<Reply, End>)]
fn move_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (from, to, flags): (Va, Va, Flags)) -> Result<Reply, End> {
    let replace = move_flags(flags.0).ok_or_else(|| unsupported(api, Kernel32Case::MoveFlagsUnmeasured))?;
    relocate(ctx, api, chars, from.get(), to.get(), Ask::Move { replace })
}

/// # 契約
/// - 拒む: `move_file_ex` の拒むもの
/// - 後: `move_file_ex` の答え (名前は既定の ANSI コードページ) @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `move_file_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn move_file_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Flags)) -> Result<Reply, End> {
    move_file_ex(ctx, "MoveFileExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: MoveFileExA と同じ
/// - 後: MoveFileExA と同じ (名前は UTF-16) @test(sake::guests movecopyw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Flags)) -> Result<Reply, End>)]
fn move_file_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, Flags)) -> Result<Reply, End> {
    move_file_ex(ctx, "MoveFileExW", Chars::Wide, args)
}

/// `MoveFileWithProgressA(元, 先, 進み具合の関数, 渡す値, 旗)`。
///
/// 進み具合の関数は、ボリュームをまたいで写すときだけ呼ぶ。sake の移し元と先は同じボリュームの中なので呼ばない。
///
/// # 契約
/// - 拒む: MoveFileExA と同じ
/// - 後: MoveFileExA と同じで、進み具合の関数は呼ばない @test(sake::guests moveprogress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `move_file_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Flags)) -> Result<Reply, End>)]
fn move_file_with_progress_a(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to, _progress, _data, flags): (Va, Va, Va, Va, Flags)) -> Result<Reply, End> {
    move_file_ex(ctx, "MoveFileWithProgressA", Chars::Ansi, (from, to, flags))
}

/// # 契約
/// - 拒む: MoveFileExW と同じ
/// - 後: MoveFileWithProgressA と同じ (名前は UTF-16) @test(sake::guests moveprogress::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `move_file_ex` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va, Flags)) -> Result<Reply, End>)]
fn move_file_with_progress_w(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to, _progress, _data, flags): (Va, Va, Va, Va, Flags)) -> Result<Reply, End> {
    move_file_ex(ctx, "MoveFileWithProgressW", Chars::Wide, (from, to, flags))
}

/// 道筋 `pair.from` のファイルかディレクトリを `pair.to` へ移す (`replace` なら先に在るファイルを置き換える)。
///
/// # 契約
/// - 拒む: 中のファイルの写像が残るディレクトリを移すこと、置き換える先をゲストが閉じて要求の終端を待つこと、`move_error` の写さない記憶域の失敗は `Unsupported` か `End`
/// - 後: FILE_SHARE_DELETE の無いハンドルで元を開いていれば ERROR_SHARING_VIOLATION、ディレクトリの中のファイルか置き換える先を開いていれば (FILE_SHARE_DELETE でも) ERROR_ACCESS_DENIED、ディレクトリを自分の下へ移すなら ERROR_INVALID_PARAMETER、読み取り専用のファイルを置き換えるなら ERROR_ACCESS_DENIED で FALSE。他は記憶域で移し、開いているファイルの道筋と属性を付け替え、移したファイルに ARCHIVE を足して TRUE (最後のエラーは変えない)。記憶域の失敗は `move_error` のエラーで FALSE @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: 元、先の開いているファイルを確かめてから記憶域で移す
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &Pair, bool) -> Result<Reply, End>)]
pub fn move_pair(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, pair: &Pair, replace: bool) -> Result<Reply, End> {
    let Pair { from, to, folded_from, folded_to } = pair;
    let files = &ctx.core().files;
    if let Some(obstacle) = files.name_obstacle(folded_from, NAME_ONLY) {
        return ctx.fail(obstacle_error(obstacle), FALSE);
    }
    // 中のファイルを開いていれば、FILE_SHARE_DELETE でも移さない (move.dir_open_inside・move.dir_open_inside_shared_delete)。
    if files.held_below(folded_from) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if held_below(ctx, folded_from) {
        return Err(unsupported(api, Kernel32Case::MoveAroundMapping));
    }
    if into_itself(folded_from, folded_to) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if replace && folded_from != folded_to {
        // FILE_SHARE_DELETE で開いていても置き換えない (guest/movecopy.golden の ex.replace_open_target_shared_delete)。
        if files.held_at(folded_to) {
            return ctx.fail(WinError::ACCESS_DENIED, FALSE);
        }
        if files.in_table(folded_to) {
            return Err(unsupported(api, Kernel32Case::ReplaceClosedAwaitingRequests));
        }
        // 読み取り専用のファイルは置き換えない (guest/fileattr.golden の target.replace_readonly)。
        if guarded(marks_of_name(ctx, folded_to), attributes::READONLY) {
            return ctx.fail(WinError::ACCESS_DENIED, FALSE);
        }
    }
    let over = replace && folded_from != folded_to && length_of(ctx, to).is_ok();
    let kind = if ctx.core().watches.is_empty() {
        Kind::File
    } else {
        match kind_of(ctx, from, Ending::Name)? {
            Ok(kind) => kind,
            // 開けない名前は、続く移動がその失敗で終わるので、種類は使われない。
            Err(WinError { .. }) => Kind::File,
        }
    };
    if ctx.core().files.secured() && folded_from != folded_to {
        let node = if length_of(ctx, from) == Err(StorageError::IsDirectory) { Node::Folder } else { Node::File };
        secured::require(ctx, api, folded_from, Doing::Remove(node))?;
        secured::require(ctx, api, folded_to, match node {
            Node::File => Doing::PutFile,
            Node::Folder => Doing::MakeFolder,
        })?;
        // 移したものは、前の記述子を持ったままになる (guest/namedsec.golden の moved)。
        ctx.parts().1.files.pin_security(folded_from, node);
    }
    match ctx.env().host.relocate(from, to, Relocation { how: Relocate::Move, replace }) {
        Ok(_) => {
            let now = file_time(ctx);
            let files = &mut ctx.parts().1.files;
            if folded_from != folded_to {
                files.renamed(folded_from, folded_to, over, now);
                follow_move(ctx, folded_from, Some(folded_to));
            }
            // 移したファイルは ARCHIVE を持つ (attr.readonly.move.to)。ディレクトリの印は変えない (rodir.rename.to)。
            let mut archived = false;
            if let Some(Marks::File(marks)) = marks_of_name(ctx, folded_to) {
                let files = &mut ctx.parts().1.files;
                archived = marks != marks.archived();
                files.mark(folded_to.clone(), Marks::File(marks.archived()));
            }
            let (_, core, env) = ctx.parts();
            notify::renamed(core, env, (folded_from, folded_to), kind, over, archived)?;
            Ok(Reply::Return(TRUE))
        }
        Err(error) => match move_error(error) {
            Some(guest) => ctx.fail(guest, FALSE),
            None => Err(End::Host(error)),
        },
    }
}

/// # 契約
/// - 拒む: `relocate` の拒むもの
/// - 後: `bFailIfExists` が 0 でなければ先が在るとき写さず、`relocate` の写す答え @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn copy_file_a(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to, fail): (Va, Va, Bool32)) -> Result<Reply, End> {
    relocate(ctx, "CopyFileA", Chars::Ansi, from.get(), to.get(), Ask::Copy { fail: fail.0 != 0 })
}

/// # 契約
/// - 拒む: CopyFileA と同じ
/// - 後: CopyFileA と同じ (名前は UTF-16) @test(sake::guests movecopyw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `relocate` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn copy_file_w(ctx: &mut Ctx<'_, '_, Kernel32>, (from, to, fail): (Va, Va, Bool32)) -> Result<Reply, End> {
    relocate(ctx, "CopyFileW", Chars::Wide, from.get(), to.get(), Ask::Copy { fail: fail.0 != 0 })
}

/// CopyFileA が元を開くときに許す共有 (書いている他のハンドルがあっても読む、guest/movecopy.golden の copy.open_source_read_share)。
const SOURCE: Opening = Opening { access: Access::READ, share: Share { read: true, write: true, delete: false }, vanishes: false };
/// CopyFileA が先を開くときに許す共有 (読んでいる他のハンドルがあっても書く、copy.open_target_shared)。
const TARGET: Opening = Opening { access: Access::WRITE, share: Share { read: true, write: true, delete: false }, vanishes: false };

/// 道筋 `pair.from` のファイルの中身を `pair.to` へ写す (`fail` なら先が在れば写さない)。
///
/// # 契約
/// - 拒む: `copy_error` の写さない記憶域の失敗は `Unsupported` か `End`
/// - 後: 同じファイル (ハードリンクの二つの名前も) へは、`fail` なら ERROR_FILE_EXISTS、でなければ ERROR_SHARING_VIOLATION で FALSE。元か先を開いたハンドルの共有と衝突すれば ERROR_SHARING_VIOLATION、`fail` でなく先が読み取り専用・隠し・システムなら ERROR_ACCESS_DENIED、写像の残るファイルなら ERROR_USER_MAPPED_FILE で FALSE。写した範囲に元か先の錠があれば `copy_locked` の答え。他は記憶域で写し、先を開いているファイルの長さを写した長さにし、先の印を `copied`、先の書いた時刻を元の書いた時刻にし、最後のエラーを 0 にして TRUE。記憶域の失敗は `copy_error` のエラーで FALSE @test(sake::guests movecopy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: 元、先の開いているファイルを確かめてから記憶域で写す
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Pair, bool) -> Result<Reply, End>)]
pub fn copy_pair(ctx: &mut Ctx<'_, '_, Kernel32>, pair: &Pair, fail: bool) -> Result<Reply, End> {
    let Pair { from, to, folded_from, folded_to } = pair;
    if same_file(ctx, from, to)? {
        return ctx.fail(if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION }, FALSE);
    }
    if let Some(obstacle) = obstacle_at(ctx, folded_from, SOURCE).or_else(|| obstacle_at(ctx, folded_to, TARGET)) {
        return ctx.fail(obstacle_error(obstacle), FALSE);
    }
    let (source, target) = (marks_of_name(ctx, folded_from), marks_of_name(ctx, folded_to));
    // 読み取り専用・隠し・システムのファイルへは写さない (attr.readonly.copy_onto・target.copy_onto_hidden・target.copy_onto_system)。
    if !fail && guarded(target, attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    let over = !fail && length_of(ctx, to).is_ok();
    // 写像の残るファイルへは写さない (guest/filemapro.golden の copy_over)。
    if !fail && held(ctx, folded_to).is_some() {
        return ctx.fail(USER_MAPPED_FILE, FALSE);
    }
    let before = notify::length_before(ctx, to)?;
    secured::require(ctx, "CopyFileA", folded_from, Doing::Read)?;
    secured::require(ctx, "CopyFileA", folded_to, Doing::PutFile)?;
    match ctx.env().host.relocate(from, to, Relocation { how: Relocate::Copy, replace: !fail }) {
        Ok(len) => {
            let whole = Span::within(sake_geom::Span { start: 0, len });
            let files = &ctx.core().files;
            if files.locked(folded_from, whole, Usage::Read) || files.locked(folded_to, whole, Usage::Write) {
                return copy_locked(ctx, pair, over);
            }
            let now = file_time(ctx);
            let files = &mut ctx.parts().1.files;
            files.replaced(folded_to, len);
            files.wrote_copy(folded_from, folded_to, over, now);
            files.mark(folded_to.clone(), Marks::File(copied(source, target)));
            let (_, core, env) = ctx.parts();
            notify::copied(core, env, folded_to, before, len)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(TRUE))
        }
        Err(error) => match copy_error(error) {
            Some(guest) => ctx.fail(guest, FALSE),
            None => Err(End::Host(error)),
        },
    }
}

/// 写す範囲に錠があった CopyFileA の終わり: 途中まで作った (`over` なら在ったものに書いた) 写し先 `pair.to` を消して断る (在った写し先も残らない、guest/filelock.golden の copy.first・copy.over)。
///
/// # 契約
/// - 拒む: 写し先を開いたままか、変化の通知があれば `Unsupported`、写し先を消せなければ `End`
/// - 後: 写し先を消して印を忘れ、写してから消した時刻を覚え、ERROR_LOCK_VIOLATION で FALSE @test(sake::guests filelock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写し先を消した後で最後のエラーを書く途中で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Pair, bool) -> Result<Reply, End>)]
fn copy_locked(ctx: &mut Ctx<'_, '_, Kernel32>, pair: &Pair, over: bool) -> Result<Reply, End> {
    let Pair { from: _, to, folded_from, folded_to } = pair;
    if ctx.core().files.in_table(folded_to) {
        return Err(unsupported("CopyFileA", Kernel32Case::CopyLockedOntoOpen));
    }
    notify::refuse_watched(ctx, "CopyFileA", Kernel32Case::CopyLockedWatched)?;
    ctx.env().host.change(to, Change::RemoveFile).map_err(End::Host)?;
    let now = file_time(ctx);
    let files = &mut ctx.parts().1.files;
    files.wrote_copy(folded_from, folded_to, over, now);
    files.removed(folded_to, Entry::File, now);
    ctx.fail(WinError::LOCK_VIOLATION, FALSE)
}

/// 覚えている印 `marks` がファイルの印で、立つ所 `bits` のどれかを持つか (置き換えと写しを拒む印)。
///
/// # 契約
/// - 後: ファイルの印が `bits` のどれかを持つなら真、ディレクトリの印と覚えていない名前は偽 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(copied_marks)
///
/// 篩型で絞らない: 立つ所はどの値でも (比べるだけ)
pub(super) const fn guarded(marks: Option<Marks>, bits: u32) -> bool {
    match marks {
        Some(Marks::File(marks)) => marks.any(bits),
        Some(Marks::Directory(_)) | None => false,
    }
}

/// 写した先の印: 元の印 `source` (覚えていなければ作った直後の印) に ARCHIVE と在った先のファイルの印 `target` を足す
/// (attr.readonly.copy.to・target.copy_hidden_source.to・combo.copy_hidden_onto_marked.to・guest/movecopy.golden の copy.onto_temporary)。
///
/// # 契約
/// - 後: 元のファイルの印の `archived` と、在った先のファイルの印の和 @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests movecopy::the_default_host_matches_windows) @kani(copied_marks)
pub(super) const fn copied(source: Option<Marks>, target: Option<Marks>) -> Attributes {
    Marks::file_or(source, Attributes::FRESH_FILE).archived().joined(Marks::file_or(target, Attributes::FRESH_DIRECTORY))
}

#[cfg(kani)]
mod proofs;

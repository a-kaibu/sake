//! 名前の属性を変える (kernel32 の `SetFileAttributesA`・`SetFileAttributesW`)。
//!
//! sake の記憶域は属性を持たないので、変えた属性は実行の間だけ道筋ごとに覚え ([`crate::svc::files::Files::mark`])、
//! GetFileAttributesA・FindFirstFileA が答え、CreateFileA・DeleteFileA・RemoveDirectoryA・CopyFileA・MoveFileExA が
//! 読み取り専用・隠し・システムの印で拒む。どの立つ所が残るかは CI の Windows で測った (guest/fileattr.golden の attr.*・bit.*)。

use sake_num::{Absent, OrAbsent as _};

use crate::host::{FoldedPath, HostPath};
use crate::win::kernel32::look::{length_of, marks_of_name};
use crate::guest::Va;
use crate::win::args::Flags;
use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::folders::{Chars, Named, read_path_ending};
use crate::win::kernel32::look::{Kind, kind_of};
use crate::win::Reply;
use crate::end::End;
use crate::svc::attributes::{Attributes, Marks, TEMPORARY};
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs, notify};
use crate::win::kernel32::notify::refuse_watched;
use crate::win::kernel32::stat::{file_time, wish};
use crate::svc::stamps::{Wish, Wishes};
use crate::win::abi::{self, Guest};
use crate::win::handles::{Handle, Object};
use crate::win::report::Report;
use crate::win::word::Word;
use crate::win::state;
use sake_cpu::exec::Access;
use crate::svc::watches::Kinds;

/// 属性を変える関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "SetFileAttributesA", portable set_file_attributes_a),
    api!(Kernel32, "SetFileAttributesW", portable set_file_attributes_w),
];

/// 名前 `name` の属性を `bits` にする。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒む名前、根 (属性を変えるのは測っていない) は `Unsupported`。記憶域の失敗は `End`
/// - 後: ファイルは `bits` の残る立つ所 ([`Attributes::set`]) を、ディレクトリはそれを覚えて TRUE (最後のエラーは変えない)。ディレクトリへ TEMPORARY を渡せば ERROR_INVALID_PARAMETER、ファイルの名前が区切りで終われば ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラーで FALSE。開いているファイルにも変える (attr.*・bit.*・open.exclusive.readonly) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Flags)) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, bits): (Va, Flags)) -> Result<Reply, End> {
    let (path, ending) = match read_path_ending(ctx, api, name.get(), chars)? {
        (Named::Path(path), ending) => (path, ending),
        (Named::Fail(error), _) => return ctx.fail(error, FALSE),
        (Named::Raise(reply), _) => return Ok(reply),
    };
    if path.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    let kind = match kind_of(ctx, &path, ending)? {
        Ok(kind) => kind,
        Err(error) => return ctx.fail(error, FALSE),
    };
    match marks_of(kind, bits.0) {
        Some(marks) => {
            let folded = path.folded();
            adopt_link(ctx, &path);
            remember(ctx, &folded, kind, marks)?;
            Ok(Reply::Return(TRUE))
        }
        None => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    }
}

/// 種類 `kind` の名前 `path` の印を `marks` にし、変われば属性の変化を知らせる。
///
/// # 契約
/// - 後: 印を覚え、前と違えば見張りに属性の変化を知らせる @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests ntbasic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を覚えた後で知らせる途中で止まる
fn remember(ctx: &mut Ctx<'_, '_, Kernel32>, path: &FoldedPath, kind: Kind, marks: Marks) -> Result<(), End> {
    let before = marks_of_name(ctx, path).absent(Absent::Unset, fresh(kind));
    let (_, core, env) = ctx.parts();
    core.files.mark(path.clone(), marks);
    notify::changed(core, env, path, Kinds::ATTRIBUTES.when(before != marks))
}

/// FILE_BASIC_INFORMATION の大きさ (作った・触れた・書いた・変えた時刻と属性、8 の揃え)。
const BASIC_SIZE: u32 = 40;
/// STATUS_INFO_LENGTH_MISMATCH。
const INFO_LENGTH_MISMATCH: u32 = 0xC000_0004;
/// STATUS_INVALID_HANDLE。
const BAD_HANDLE: u32 = 0xC000_0008;
/// STATUS_INVALID_PARAMETER。
const BAD_PARAMETER: u32 = 0xC000_000D;
/// STATUS_ACCESS_DENIED。
const DENIED: u32 = 0xC000_0022;
/// STATUS_ACCESS_VIOLATION。
const VIOLATION: u32 = 0xC000_0005;

/// ntdll の NtSetInformationFile の FileBasicInformation: ハンドルの指すファイルかディレクトリの時刻と属性を変える。
///
/// 時刻は 0 なら変えず、全てのビットが立てば動かさない。変えた時刻 (ChangeTime) は sake の関数のどれも返さないので持たない。
/// 属性は 0 なら変えない。
///
/// # 契約
/// - 拒む: ファイルでもディレクトリでもないハンドル (無いものを除く)、測っていない負の時刻、見張られているディレクトリの中の変化は `Unsupported`
/// - 後: 書けない `block` と読めない `info` は STATUS_ACCESS_VIOLATION、40 バイトより短ければ STATUS_INFO_LENGTH_MISMATCH、無いハンドルは STATUS_INVALID_HANDLE、属性と時刻を変えられないハンドルは STATUS_ACCESS_DENIED、ディレクトリへの TEMPORARY は STATUS_INVALID_PARAMETER。他は変えて `block` に STATUS_SUCCESS と 0 を書き、STATUS_SUCCESS を返す。最後のエラーは変えない @test(sake::guests ntbasic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 時刻を変えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(in crate::win) fn nt_set_basic(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, (block, info, length): (Va, Va, u32)) -> Result<Reply, End> {
    let report = Report::Status(block, needs::word(ctx));
    let size = if needs::word(ctx) == Word::Wide { 16 } else { 8 };
    if abi::probe(ctx.process(), ctx.env(), block, size, Access::Write).or_fault()?.is_err() {
        return Ok(Reply::Return(VIOLATION));
    }
    if length < BASIC_SIZE {
        return Ok(Reply::Return(INFO_LENGTH_MISMATCH));
    }
    let Ok(bytes) = abi::read_value::<[u8; 40]>(ctx.process(), ctx.env(), info).or_fault()? else { return Ok(Reply::Return(VIOLATION)) };
    let (path, kind, key, stampable) = match ctx.core().handles.get(handle) {
        Some(Object::File(key)) => {
            let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            (open.path().clone(), Kind::File, key, open.stampable())
        }
        Some(Object::Directory(key)) => {
            let open = ctx.core().files.directory(key).ok_or(state("ハンドルの指すディレクトリが無い"))?;
            (open.path().clone(), Kind::Directory, key, open.stampable())
        }
        None => return Ok(Reply::Return(BAD_HANDLE)),
        Some(_) => return Err(unsupported(api, Kernel32Case::SetTimeOtherHandle)),
    };
    if !stampable {
        return Ok(Reply::Return(DENIED));
    }
    let [a0, a1, a2, a3, a4, a5, a6, a7, b0, b1, b2, b3, b4, b5, b6, b7, c0, c1, c2, c3, c4, c5, c6, c7, _, _, _, _, _, _, _, _, d0, d1, d2, d3, _, _, _, _] = bytes;
    let asked = [[a0, a1, a2, a3, a4, a5, a6, a7], [b0, b1, b2, b3, b4, b5, b6, b7], [c0, c1, c2, c3, c4, c5, c6, c7]];
    let mut times = [Wish::Leave; 3];
    for (wanted, time) in times.iter_mut().zip(asked) {
        *wanted = wish(u64::from_le_bytes(time)).map_err(|case| unsupported(api, case))?;
    }
    let bits = u32::from_le_bytes([d0, d1, d2, d3]);
    let marks = if bits == 0 {
        None
    } else {
        match marks_of(kind, bits) {
            Some(marks) => Some(marks),
            None => return Ok(Reply::Return(BAD_PARAMETER)),
        }
    };
    refuse_watched(ctx, api, Kernel32Case::SetTimeWatched)?;
    let now = file_time(ctx);
    let [created, accessed, written] = times;
    let wishes = Wishes { created, accessed, written };
    match kind {
        Kind::File => ctx.parts().1.files.set_times(key, wishes, now),
        Kind::Directory => ctx.parts().1.files.set_directory_times(key, wishes, now),
    }
    if let Some(marks) = marks {
        remember(ctx, &path, kind, marks)?;
    }
    if let Some((at, done)) = report.written(0)
        && let Err(reply) = ctx.write_or_raise(at, &done)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(report.finished(0)))
}

/// 属性を変える名前 `path` が、前の実行で作られたリンクのある (まだ知らない) ファイルの名前なら、組に入れる。開かずに
/// 変えた属性も、他の名前で見えるようにする。
fn adopt_link(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) {
    let linked = ctx.env().host.identify(path).is_ok_and(|found| found.is_some_and(|identity| identity.links > 1));
    if linked && let Ok(len) = length_of(ctx, path) {
        let (_, core, env) = ctx.parts();
        core.files.linked_file(&path.folded(), len, &mut *env.host);
    }
}

/// SetFileAttributesA: ANSI の名前の [`set`]。
///
/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: [`set`] と同じ @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn set_file_attributes_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags)) -> Result<Reply, End> {
    set(ctx, "SetFileAttributesA", Chars::Ansi, args)
}

/// SetFileAttributesW: UTF-16 の名前の [`set`]。
///
/// # 契約
/// - 拒む: [`set`] と同じ
/// - 後: [`set`] と同じ @test(sake::guests findex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn set_file_attributes_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags)) -> Result<Reply, End> {
    set(ctx, "SetFileAttributesW", Chars::Wide, args)
}

/// 種類 `kind` の、覚えていない名前の印 (作った直後の印)。
///
/// # 契約
/// - 後: ファイルなら `FRESH_FILE`、ディレクトリなら `FRESH_DIRECTORY` の印 @kani(set_attributes_by_kind)
const fn fresh(kind: Kind) -> Marks {
    match kind {
        Kind::File => Marks::File(Attributes::FRESH_FILE),
        Kind::Directory => Marks::Directory(Attributes::FRESH_DIRECTORY),
    }
}

/// 種類 `kind` の名前へ SetFileAttributesA で `bits` を渡したときに覚える印。
///
/// # 契約
/// - 拒む: ディレクトリへ TEMPORARY を渡せば `None` (bit.b08 の dir)
/// - 後: 種類の印の [`Attributes::set`] @test(sake::guests fileattr::the_default_host_matches_windows) @kani(set_attributes_by_kind)
///
/// 篩型で絞らない: 立つ所はどの値でも (捨てるだけ)
const fn marks_of(kind: Kind, bits: u32) -> Option<Marks> {
    match kind {
        Kind::File => Some(Marks::File(Attributes::set(bits))),
        Kind::Directory if bits & TEMPORARY != 0 => None,
        Kind::Directory => Some(Marks::Directory(Attributes::set(bits))),
    }
}

#[cfg(kani)]
mod proofs;

//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::counts::Halves32;
use sake::win::leaf::{Finished, called};
use sake::win::kernel32::mapping::{align_up, SectionProtect};
use crate::mapping::{existing_name, publish};
use sake::end::End;
use sake::guest::PAGE;
use sake::host::{FoldedPath, Transfer};
use sake::win::api::{unsupported, pseudo};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{whole_bytes, issue};
use sake::win::{Answered, state, Outgoing, Pending, Reply, Whole};
use sake::win::kernel32::mapping::backed::SectionRead;
use sake_kernel32_core::memory::spot::Spot;
use sake_num::Clamped as _;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::objects::ObjectName;

/// ERROR_USER_MAPPED_FILE
pub(crate) const USER_MAPPED_FILE: WinError = WinError::code::<1224>();

/// ERROR_FILE_INVALID
const FILE_INVALID: WinError = WinError::code::<1006>();

/// 写像の大きさの決まり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Extent {
    /// 写像の大きさ。
    Valid(u32),
    /// Windows が拒む大きさと、その最後のエラー。
    Refused(WinError),
    /// 扱わない大きさ。
    Unsupported(Kernel32Case),
}

/// 大きさ `file` のファイルを裏にする、指定の大きさ `asked` (0 はファイル全体) の読むだけの写像の大きさ。
///
/// # 契約
/// - 後: 空のファイルの全体は ERROR_FILE_INVALID、ファイルより大きければ ERROR_NOT_ENOUGH_MEMORY、4 GiB 以上は扱わない、他は指定の大きさ (0 はファイルの大きさ) @test(sake::guests filemapro::the_default_host_matches_windows) @kani(backed_extents_stay_inside_the_file)
const fn extent(file: u64, asked: u64) -> Extent {
    if file == 0 && asked == 0 {
        return Extent::Refused(FILE_INVALID);
    }
    if asked > file {
        return Extent::Refused(WinError::NOT_ENOUGH_MEMORY);
    }
    let len = if asked == 0 { file } else { asked };
    let [a, b, c, d, 0, 0, 0, 0] = len.to_le_bytes() else { return Extent::Unsupported(Kernel32Case::MappingOver4GiB) };
    Extent::Valid(u32::from_le_bytes([a, b, c, d]))
}

/// ファイルのハンドル `file` を裏にする写像を作る (大きさは `high` と `low`)。
///
/// # 契約
/// - 拒む: 疑似ハンドル、ファイルでもイベントでもないハンドル、書ける写像 (読み書きできるハンドルの)、PAGE_EXECUTE_READWRITE、同じハンドルの読み書きの途中、4 GiB 以上の大きさ、要求か実体を作れないなら `End`
/// - 後: 無いハンドルとイベントは ERROR_INVALID_HANDLE、読めないハンドル、書けないハンドルの書ける写像、PAGE_EXECUTE_READ は ERROR_ACCESS_DENIED、大きさは [`extent`] の答えで NULL。同じ名前の写像があればその答え。他は中身の読み込みを出してスレッドを待たせ、[`settled`] が答える @test(sake::guests filemapro::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 3], SectionProtect, Option<ObjectName>) -> Result<Reply, End>)]
pub(super) fn create_backed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [file, high, low]: [u32; 3], protect: SectionProtect, name: Option<ObjectName>) -> Result<Reply, End> {
    pseudo(api, file)?;
    let key = match ctx.core().handles.get(Handle(file)) {
        Some(Object::File(key)) => key,
        None | Some(Object::Event(_)) => return ctx.fail(WinError::INVALID_HANDLE, 0),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Change(_) | Object::Port(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Socket(_) | Object::Process(_) | Object::Timer(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_)) => {
            return Err(unsupported(api, Kernel32Case::MappingOfOtherHandle));
        }
    };
    let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
    // 開いたハンドルは実行の権利 (GENERIC_EXECUTE) を持たないので、実行する写像は作れない (whole の後の execute_read・reader.execute)。
    let granted = match protect {
        SectionProtect::ReadOnly | SectionProtect::WriteCopy => open.readable(),
        SectionProtect::ReadWrite => open.readable() && open.writable(),
        SectionProtect::ExecuteRead => false,
        SectionProtect::ExecuteReadWrite => return Err(unsupported(api, Kernel32Case::UnmeasuredSectionProtect)),
    };
    if !granted {
        return ctx.fail(WinError::ACCESS_DENIED, 0);
    }
    if matches!(protect, SectionProtect::ReadWrite) {
        return Err(unsupported(api, Kernel32Case::FileBackedMapping));
    }
    if open.busy() {
        return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
    }
    let (token, path) = (open.token(), open.path().clone());
    let size = ctx.core().files.length(key).ok_or(state("開いたファイルの長さが無い"))?;
    let len = match extent(size, Halves32 { low, high }.quad()) {
        Extent::Valid(len) => len,
        Extent::Refused(error) => return ctx.fail(error, 0),
        Extent::Unsupported(case) => return Err(unsupported(api, case)),
    };
    if let Some(shared) = name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        let answered = existing_name(ctx, shared)?;
        ctx.set_last_error(answered.error)?;
        return Ok(Reply::Return(answered.value));
    }
    // 最後のページの、写像の大きさの後ろもファイルの中身を見せる。
    let whole = align_up(len, sake_mem::guest::To(PAGE)).ok_or(unsupported(api, Kernel32Case::MappingOver4GiB))?;
    let asked = u32::clamped(size).min(whole);
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Read { file: token, offset: 0, len: asked }), Some(key))? else {
        return Err(unsupported(api, Kernel32Case::FileMappingOutOfResources));
    };
    ctx.dll_mut().section_reads.insert(io, SectionRead { api: called(crate::TABLES, api)?, path: Some(path), len, asked, protect, name, writes: Vec::new() });
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Section, answer: None }))
}

/// `path` のディレクトリの下のファイルを裏にする写像があるか。
///
/// # 契約
/// - 後: 裏のファイルの道筋が `path` の下 (`path` そのものは除く) の写像があれば真 @test(sake::guests filemapro::the_default_host_matches_windows)
pub(crate) fn held_below(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> bool {
    let dll = ctx.dll();
    let backed = dll.mappings.sections.values().filter_map(|section| section.file.as_ref());
    backed.chain(dll.section_reads.values().filter_map(|read| read.path.as_ref())).any(|file| {
        file.parts().len() > path.parts().len() && file.parts().starts_with(path.parts())
    })
}

/// ファイルを切り詰めようとしたときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cut {
    /// 長さを変えてよい。
    Free,
    /// ERROR_USER_MAPPED_FILE ([`USER_MAPPED_FILE`])。
    Refused,
    /// 測っていない: 最も大きい写像より長い所までの切り詰め。
    Unmeasured,
}

/// 大きさ `file` のファイルを `len` にするとき、最も大きい写像の大きさが `held` (無ければ `None`) なら切り詰めてよいか。
///
/// # 契約
/// - 後: 写像が無いか、縮めないなら Free。写像の大きさより短くするなら Refused、写像を残して縮めるなら Unmeasured (guest/filemapro.golden の shrink・same_size・extend・zero) @test(sake::guests filemapro::the_default_host_matches_windows) @kani(mapped_files_are_not_cut)
pub(crate) const fn cut(held: Option<u32>, file: u64, len: u64) -> Cut {
    let Some(held) = held else { return Cut::Free };
    let [a, b, c, d] = held.to_le_bytes();
    if len >= file {
        Cut::Free
    } else if len < u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]) {
        Cut::Refused
    } else {
        Cut::Unmeasured
    }
}

/// 写像の中身の読み込みが終端した。中身を実体に入れて写像を作り、答えを返す。ファイルはゲストのものなので閉じない。
///
/// # 契約
/// - 拒む: 覚えていない要求、読み込みの失敗か取消、実体を作れない、鍵かハンドルが尽きれば `End`
/// - 後: 中身と、読む間に同じファイルへ書いた内容を実体に入れ、新しい写像のハンドルと最後のエラー 0。読む間に同じ名前のオブジェクトができていればその答え @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読み込みの記録を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Finished) -> Result<Answered, End>)]
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Finished { io, file, outcome, data } = finished;
    let read = ctx.dll_mut().section_reads.remove(&io).ok_or(state("写像の無いファイルの読み込み"))?;
    {
        let (_, core, env) = ctx.parts();
        core.files.end(file, 0, None, env.host);
    }
    let Some(bytes) = whole_bytes(outcome, u64::from(read.asked), data)? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingReadFailed));
    };
    if let Some(shared) = read.name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        return existing_name(ctx, shared);
    }
    let whole = align_up(read.len, sake_mem::guest::To(PAGE)).ok_or(state("写像の大きさ"))?;
    let process = ctx.process();
    let Ok(backing) = ctx.env().create_shared(process, u64::from(whole))? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingOutOfResources));
    };
    let written = std::iter::once((0, bytes)).chain(read.writes.iter().map(|(offset, data)| (*offset, data.bytes())));
    for (offset, bytes) in written {
        if let Some(bytes) = (Spot { whole: u64::from(whole), offset }).inside(bytes)
            && !ctx.env().write_shared(backing, offset, bytes)
        {
            return Err(state("写像の実体へ書けない"));
        }
    }
    let handle = publish(ctx, backing, read.len, (read.protect, false), read.name, read.path)?;
    Ok(Answered { value: handle.0, error: WinError::SUCCESS })
}

/// 道筋 `path` のファイルを裏にする写像 (読み込みの途中のものも) のうち最も大きいものの大きさ。
///
/// # 契約
/// - 拒む: そのファイルを裏にする写像が無ければ `None`
/// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
#[must_use]
pub fn held(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> Option<u32> {
    let dll = ctx.dll();
    let mut largest = dll.mappings.largest_on(path);
    for read in dll.section_reads.values() {
        if read.path.as_ref() == Some(path) {
            largest = largest.max(Some(read.len));
        }
    }
    largest
}

/// 記憶域で `from` のファイルを `to` へ移した (`None` なら消した)。写像はファイルに付いていき、置き換わった `to` のファイルの写像は離れる。
///
/// # 契約
/// - 後: `from` を裏にする写像の裏の道筋は `to`。前に `to` を裏にしていた写像 (`from` と違うとき) は中身を保ってファイルから離れる (guest/filemapro.golden の move・replace・delete の still) @test(sake::guests filemapro::the_default_host_matches_windows)
pub fn follow_move(ctx: &mut Ctx<'_, '_, Kernel32>, from: &FoldedPath, to: Option<&FoldedPath>) {
    let dll = ctx.dll_mut();
    for section in dll.mappings.sections.values_mut() {
        relink(&mut section.file, from, to);
    }
    for read in dll.section_reads.values_mut() {
        relink(&mut read.path, from, to);
    }
}

/// `from` のファイルを `to` へ移した (`None` なら消した) 後の、写像の裏の道筋 `file` を直す。
///
/// # 契約
/// - 後: `from` は `to` に、`from` と違う `to` は `None` (置き換わった) になり、他は変わらない @test(sake::guests filemapro::the_default_host_matches_windows)
fn relink(file: &mut Option<FoldedPath>, from: &FoldedPath, to: Option<&FoldedPath>) {
    if file.as_ref() == Some(from) {
        *file = to.cloned();
    } else if file.as_ref() == to {
        *file = None;
    }
}

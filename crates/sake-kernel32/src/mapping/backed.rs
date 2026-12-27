//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

#[cfg(kani)]
mod proofs;

use sake_num::Clamped as _;
use sake::win::kernel32::mapping::{SectionProtect, align_up, existing_name};
use sake::end::End;
use sake::guest::PAGE;
use sake::host::{FoldedPath, Transfer};
use sake::win::leaf::called;
use sake::win::api::{pseudo, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::issue;
use sake::win::kernel32::objects::ObjectName;
use sake::win::{Outgoing, Pending, Reply, Whole, state};
use sake::win::kernel32::mapping::backed::SectionRead;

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
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を作った後で待機か発行の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    let len = match extent(size, (u64::from(high) << 32) | u64::from(low)) {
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
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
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

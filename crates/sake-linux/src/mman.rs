//! メモリの管理のシステムコール (mmap・munmap・mprotect・brk) と、スタックの伸び。
//!
//! 置き場所は、番地の無作為化を切った Linux (`setarch -R`) と同じ決め方をする: 新しいマッピングは [`Abi::mmap_base`] (実行を始めた時のスタックの上限で決まる) から下へ、
//! 入る最も高い空きに置き、無ければ [`Abi::bottom_up_base`] から上へ探す。

use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::limits::StackLimit;
use sake_linux_core::maps::Backings;
use sake_linux_core::stat::Span;
use kome::{Access, Prot, Resource};
use sake_guestmem::region::Region;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Areas, Kind, SharedObject};
use sake_linux_core::ipc::shm::Change;
mod attach;
pub(crate) use attach::{Placement, Segment as SharedSegment};
use sake_process::demand::Growth;
use sake_process::space::{PAGE_BYTES, Space, Allowed, granting, is_accessible};

use crate::abi::Abi;
use crate::elf::StackMark;
use crate::end::Case;
use crate::errno::Errno;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
mod observe;
mod change;
mod map;
mod listed;
mod request;
mod place;
mod refresh;

pub use self::request::{Direction, Failure, FileMap, Mapping, Source, Waits};

/// 上から下へ探すときの、最も低い番地。
const SEARCH_LOWEST: u64 = PAGE_BYTES;
/// 伸びるスタックの下に空ける幅 (256 ページ)。
const GUARD_GAP: u64 = 256 * PAGE_BYTES;
/// 最初のスタックに、文字列のページの下へ足す幅。
const STACK_EXTRA: u64 = 128 * 1024;

/// 使われている範囲の数の上限の既定 (vm.max_map_count)。
const AREA_LIMIT: usize = 65_530;

/// mremap が一度に写す大きさ。
const MOVED_PIECE: u64 = 0x10_0000;

/// この機械のメモリの量 (16 GiB。スワップは無い)。Linux は既定 (vm.overcommit_memory = 0) で、一度に書けるようにするページがこれを
/// 超えるときだけ断る。
pub(crate) const MACHINE_MEMORY: u64 = 1 << 34;

/// システムコールの答えのうち、これより大きいものは errno の符号を変えたもの。
const ERRORS: u64 = u64::MAX - 4095;

/// mmap・mprotect の権限の旗。
const PROT_READ: u32 = 1;
pub(crate) const PROT_WRITE: u32 = 2;
const PROT_EXEC: u32 = 4;
/// 原子的な操作に使う印 (x86 でも Arm64 でも意味が無い)。
const PROT_SEM: u32 = 8;
const PROT_GROWSDOWN: u32 = 0x0100_0000;
const PROT_GROWSUP: u32 = 0x0200_0000;

/// mmap の種類 (下の 4 ビット)。
const MAP_TYPE: u32 = 0xF;
const MAP_SHARED: u32 = 1;
const MAP_PRIVATE: u32 = 2;
const MAP_SHARED_VALIDATE: u32 = 3;
const MAP_FIXED: u32 = 0x10;
const MAP_ANONYMOUS: u32 = 0x20;
const MAP_GROWSDOWN: u32 = 0x100;
const MAP_LOCKED: u32 = 0x2000;
const MAP_NORESERVE: u32 = 0x4000;
const MAP_HUGETLB: u32 = 0x4_0000;
const MAP_FIXED_NOREPLACE: u32 = 0x10_0000;

/// Linux の一つのプロセスのメモリ。
pub struct ProcessMemory<'a, R> {
    /// 内容を置いてある所。使われていても、触れるまでは内容を置かない。
    pub(crate) space: Space<'a, R>,
    /// 使われている所。
    pub(crate) layout: &'a mut Layout,
}

/// 引数の文字列の並びの先頭とバイト数と、続く環境の並びのバイト数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Strings {
    at: u64,
    arguments: u64,
    environment: u64,
}

/// 一つのプロセスの番地の使い方。内容は [`Space`] が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 番地の範囲の決まり。
    abi: Abi,
    /// 使われている所。
    areas: Areas,
    /// ファイルを写した所。
    backings: Backings,
    /// 次に置くものの番号 ([`Kind::Object`] と [`Kind::Shared`])。
    objects: u32,
    /// この空間の通し番号。分け合うものの区別に使う ([`SharedObject::maker`])。
    serial: u32,
    /// 使われている範囲の数の上限 (vm.max_map_count)。
    area_limit: usize,
    /// 置ける最も低い番地。
    lowest: u64,
    /// 望む番地が低すぎるときに上げる先で、スタックが伸びられる最も低い番地。設定がカーネルの組み込みの値 ([`Abi::lowest`]) より低くても、
    /// 組み込みの値までは下がらない。
    raised: u64,
    /// 新しい対応づけを下へ置き始める番地。実行を始めた時のスタックの上限で決まり、後で上限を替えても動かない。
    top: u64,
    /// このメモリを使うプロセスの、スタックの今の上限。
    stack_limit: StackLimit,
    /// 引数と環境の文字列を置いた所。
    strings: Strings,
    /// 実行ファイルの命令とデータの所と、最初のスタックポインタ。
    code: Span,
    data: Span,
    stack: u64,
    /// これまでの対応づけた量と置いた量の最大 (減らす前に残す)。
    largest: u64,
    most: u64,
    /// brk の初めの値と今の値。
    break_start: u64,
    break_now: u64,
    /// 読めるページを全て実行できるようにする (READ_IMPLIES_EXEC。スタックの印の無い実行ファイル)。
    read_executes: bool,
    /// System V の共有メモリの対応づけの、まだ数えていない変化。
    changes: Vec<(u32, Change)>,
    /// 写したファイルが外れたかもしれない (空間の始まりを含む)。
    unmapped: bool,
}

/// `at` を `align` の境へ下げる (`align` が 0 ならそのまま)。
fn align_down(at: u64, align: u64) -> u64 {
    at.checked_rem(align).map(|over| at.saturating_sub(over)).absent(Absent::Omitted, at)
}

/// 権限の旗 `bits` の権限。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限。書けるか実行できれば読める @kani(linux_page_protection)
const fn protection(bits: u32) -> Prot {
    // (Arm64 では、実行だけを許す FEAT_EPAN が CPU に無い)
    granting(Allowed { read: bits & PROT_READ != 0, write: bits & PROT_WRITE != 0, execute: bits & PROT_EXEC != 0 })
}

/// `start` から `unit` だけ余分に空いている所の、`unit` の倍数の最も高い番地。
///
/// # 契約
/// - 前: `unit` は 0 でなく、`start` に `unit` を足しても溢れない @caller
/// - 後: `start` より上、`unit` 以内で、`unit` の倍数 @kani(linux_huge_page_boundary)
const fn highest_aligned(start: u64, unit: u64) -> u64 {
    let end = start.saturating_add(unit);
    match end.checked_rem(unit) {
        Some(over) => end.saturating_sub(over),
        None => end,
    }
}

/// スタックの伸び。
struct Growing {
    /// 伸びられる最も低い番地。
    raised: u64,
    /// スタックの大きさの上限。
    limit: StackLimit,
}

impl Growth for Growing {
    /// スタック `area` を、すぐ下の空きの `to` まで伸ばす。伸ばせたかを返す。
    ///
    /// # 契約
    /// - 後: 下へ伸びる範囲で、大きさの上限と下の隙間を守れるなら、`to` まで伸ばして真 @test(faults_end_with_the_same_signal_as_linux)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool {
        let crowded = areas.below(to).is_some_and(|near| near.kind != Kind::Stack && is_accessible(near.prot) && to.saturating_sub(near.end) < GUARD_GAP);
        if area.kind != Kind::Stack || to < self.raised || area.end.saturating_sub(to) > self.limit.bytes() || crowded {
            return false;
        }
        areas.extend_down(&(to..area.start));
        true
    }

    /// 内容を置く所は無い。
    fn fill<R: Region>(&mut self, _: &mut Space<R>, _: Area, _: u64, _: Access) -> Result<bool, Abort> {
        Ok(false)
    }
}

impl Layout {
    /// 写したファイルが外れたかもしれないと記す。
    pub(crate) const fn unmapped(&mut self) {
        self.unmapped = true;
    }

    /// 外れたかもしれないという印を取る。
    pub(crate) const fn take_unmapped(&mut self) -> bool {
        std::mem::replace(&mut self.unmapped, false)
    }

    /// 写しているファイルの番号。
    pub(crate) fn mapped_files(&self) -> impl Iterator<Item = u32> + '_ {
        self.backings.files()
    }

    /// 通し番号 `serial` の空間へ写したプロセスの番地の使い方。これまでの最大は、写した時から数える (Linux の `dup_mm`)。
    pub(crate) fn copied(&self, serial: u32) -> Layout {
        Layout { serial, largest: 0, most: 0, ..self.clone() }
    }

    /// 何も置いていない番地。`serial` はこの空間の通し番号、`lowest` は置ける最も低い番地、`stack_limit` はスタックの上限。プログラムは [`ProcessMemory::place_program`] で置く。
    pub(crate) fn new(abi: Abi, lowest: u64, serial: u32, stack_limit: StackLimit) -> Layout {
        Layout {
            abi,
            areas: Areas::default(),
            backings: Backings::default(),
            objects: 0,
            serial,
            area_limit: AREA_LIMIT,
            lowest,
            raised: lowest.max(abi.lowest()),
            top: abi.mmap_base(stack_limit),
            stack_limit,
            strings: Strings::default(),
            code: Span::default(),
            data: Span::default(),
            stack: 0,
            largest: 0,
            most: 0,
            break_start: 0,
            break_now: 0,
            read_executes: false,
            changes: Vec::new(),
            unmapped: true,
        }
    }

    /// 新しく置くものの番号。
    const fn number(&mut self) -> u32 {
        let number = self.objects;
        self.objects = number.wrapping_add(1);
        number
    }

    /// `at` が、写したプロセスと内容を分け合う所にあるか。
    pub(crate) fn is_shared(&self, at: u64) -> bool {
        self.shared_at(at).is_some()
    }

    /// `at` を含む、写したプロセスと分け合うもの。
    pub(crate) fn shared_at(&self, at: u64) -> Option<SharedObject> {
        match self.areas.at_or_above(at) {
            Some(Area { start, kind: Kind::Shared(mapping), .. }) if start <= at => Some(mapping),
            Some(_) | None => None,
        }
    }
}

impl<R: Region> ProcessMemory<'_, R> {
}

/// 標準の入出力 (パイプ) を対応づけようとしたときの答え。
///
/// # 契約
/// - 後: 向きの合わない権限なら EACCES、種類が正しくなければ EINVAL、他は ENODEV。実行できる対応づけと MAP_SHARED_VALIDATE は扱わない使い方 @test(memory_calls_match_linux)
const fn refused_pipe(direction: Direction, kind: u32, bits: u32) -> Failure {
    match kind {
        MAP_SHARED | MAP_PRIVATE | MAP_SHARED_VALIDATE if matches!(direction, Direction::File | Direction::Regular { .. }) => Failure::Unsupported(Case::FileMapping),
        MAP_SHARED | MAP_PRIVATE if bits & PROT_EXEC != 0 => Failure::Unsupported(Case::PipeMapping),
        MAP_SHARED_VALIDATE => Failure::Unsupported(Case::PipeMapping),
        MAP_SHARED | MAP_PRIVATE => match direction {
            Direction::Write => Failure::Errno(Errno::Access),
            Direction::Read if kind == MAP_SHARED && bits & PROT_WRITE != 0 => Failure::Errno(Errno::Access),
            Direction::Read | Direction::Counter => Failure::Errno(Errno::NoDevice),
            // (装置は、呼ぶ前に分けてある)
            Direction::File | Direction::Regular { .. } | Direction::Device { .. } => Failure::Unsupported(Case::FileMapping),
        },
        _ => Failure::Errno(Errno::Invalid),
    }
}

/// 読めるページを全て実行できるようにするか。
///
/// # 契約
/// - 後: i386 で、スタックの印が無ければ真 @test(sake-linux mman::tests::only_old_i386_programs_run_what_they_read)
pub(crate) const fn read_executes(abi: Abi, mark: StackMark) -> bool {
    match (abi, mark) {
        (Abi::I386, StackMark::Absent) => true,
        (Abi::I386, StackMark::Executable | StackMark::Data) | (Abi::Arm64, StackMark::Absent | StackMark::Executable | StackMark::Data) => false,
    }
}

/// 資源の上限を ENOMEM にする。
const fn no_memory(_: Resource) -> Failure {
    Failure::Errno(Errno::NoMemory)
}

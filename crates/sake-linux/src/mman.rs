//! メモリの管理のシステムコール (mmap・munmap・mprotect・brk) と、スタックの伸び。
//!
//! 置き場所は、番地の無作為化を切った Linux (`setarch -R`) と同じ決め方をする: 新しいマッピングは [`Abi::mmap_base`] から下へ、
//! 入る最も高い空きに置き、無ければ [`Abi::bottom_up_base`] から上へ探す。

use core::ops::Range;

use sake_num::{Absent, OrAbsent as _};
use sake_linux_core::maps::{Backing, Backings};
use sake_linux_core::remap::{self, Advice, Asked, Bounds, Place, Remap, Stretch};
use sake_linux_core::stat::{Memory as Measures, Span};
use sake_linux_core::status::{Mapped, Sizes, tables};
use kome::{Instant, Access, Prot, Resource};
use sake_mem::guest::len64;
use sake_guestmem::region::Region;
use sake_cpu::alu::low32;
use sake_process::abort::Abort;
use sake_process::areas::{Wanted, Area, Areas, Kind, SharedObject, highest_gap, lowest_gap};
use sake_process::demand::{Demand, Growth};
use sake_process::space::{PAGE_BYTES, Space, Allowed, granting, is_accessible, page_down, page_up};

use crate::abi::Abi;
use crate::elf::{Addressing, Image, Malformed, Program, Segment, StackMark};
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::program::Sources;
use crate::stack::{Stack, Start};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
mod listed;

/// 上から下へ探すときの、最も低い番地。
const SEARCH_LOWEST: u64 = PAGE_BYTES;
/// 伸びるスタックの下に空ける幅 (256 ページ)。
const GUARD_GAP: u64 = 256 * PAGE_BYTES;
/// スタックの大きさの上限 (RLIMIT_STACK)。
const STACK_LIMIT: u64 = 8 * 1024 * 1024;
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
const PROT_WRITE: u32 = 2;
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

/// mmap の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMap {
    /// 望む番地。
    pub at: u64,
    /// 長さ。
    pub len: u64,
    /// 権限。
    pub bits: u32,
    /// 旗。
    pub flags: u32,
    /// 記述子。
    pub descriptor: u32,
    /// ファイルの中の位置 (バイト)。
    pub offset: u64,
}

/// 頼まれた対応づけの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// ファイルの内容を写した、自分だけのページ。
    PrivateFile,
    /// 他 (無名のもの、分け合うもの)。
    Other,
}

impl FileMap {
    /// 対応づけの種類。
    ///
    /// # 契約
    /// - 後: `MAP_PRIVATE` で無名の指定が無ければ [`Mapping::PrivateFile`] @test(file_mappings_match_linux)
    #[must_use]
    pub(crate) const fn mapping(self) -> Mapping {
        if self.flags & MAP_TYPE == MAP_PRIVATE && self.flags & MAP_ANONYMOUS == 0 { Mapping::PrivateFile } else { Mapping::Other }
    }
}

/// 対応づけを頼まれた記述子の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 読める端 (標準入力)。
    Read,
    /// 書ける端 (標準出力と標準エラー)。
    Write,
    /// ディレクトリか、ゲストの作ったパイプなど、普通のファイルでも装置でもないもの。
    File,
    /// 数を数える口。内容を持たず、どう開いていても対応づけられない。
    Counter,
    /// 普通のファイル。
    Regular {
        /// 読めるように開いたか。
        reads: bool,
    },
    /// 装置 (`/dev` の下)。`zero` なら、無名の対応づけと同じものになる。
    Device {
        /// `/dev/zero` か。
        zero: bool,
        /// 読めるように開いたか。
        reads: bool,
        /// 書けるように開いたか。
        writes: bool,
        /// 始めの位置が 0 でないか。
        shifted: bool,
    },
}

/// ゲストへ返る失敗か、実行を止める理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// ゲストへ返る。
    Errno(Errno),
    /// 扱わない使い方。
    Unsupported(Case),
    /// 実行を止める。
    End(End),
    /// システムコールの送ったシグナルで終わる。
    Killed(Signal),
    /// 他のプロセスが進むまで、システムコールは終わらない。
    Waits(Waits),
}

/// 途中で待つシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waits {
    /// どのプロセスも進めず、時刻も入力も待たないときに、実行を止める扱わない使い方。
    pub case: Case,
    /// 待つ前に写し終えた長さ。続きはここから。
    pub done: u64,
    /// この時刻になれば、呼び出しは終わる。
    pub until: Option<Instant>,
    /// 標準入力に届くのを待っている。
    pub input: bool,
    /// 名前つきパイプの相手を待っている `open` の、開き終えた記述子。
    pub opened: Option<i32>,
}

impl From<Errno> for Failure {
    fn from(error: Errno) -> Failure {
        Failure::Errno(error)
    }
}

impl From<Abort> for Failure {
    fn from(abort: Abort) -> Failure {
        Failure::End(End::from(abort))
    }
}

impl From<End> for Failure {
    fn from(end: End) -> Failure {
        Failure::End(end)
    }
}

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
}

impl Growth for Growing {
    /// スタック `area` を、すぐ下の空きの `to` まで伸ばす。伸ばせたかを返す。
    ///
    /// # 契約
    /// - 後: 下へ伸びる範囲で、大きさの上限と下の隙間を守れるなら、`to` まで伸ばして真 @test(faults_end_with_the_same_signal_as_linux)
    #[flux_rs::spec(fn(&Self, &mut Areas, Area, u64) -> bool)]
    fn grow(&self, areas: &mut Areas, area: Area, to: u64) -> bool {
        let crowded = areas.below(to).is_some_and(|near| near.kind != Kind::Stack && is_accessible(near.prot) && to.saturating_sub(near.end) < GUARD_GAP);
        if area.kind != Kind::Stack || to < self.raised || area.end.saturating_sub(to) > STACK_LIMIT || crowded {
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
    /// 通し番号 `serial` の空間へ写したプロセスの番地の使い方。これまでの最大は、写した時から数える (Linux の `dup_mm`)。
    pub(crate) fn copied(&self, serial: u32) -> Layout {
        Layout { serial, largest: 0, most: 0, ..self.clone() }
    }

    /// 何も置いていない番地。`serial` はこの空間の通し番号、`lowest` は置ける最も低い番地。プログラムは [`ProcessMemory::place_program`] で置く。
    pub(crate) fn new(abi: Abi, lowest: u64, serial: u32) -> Layout {
        Layout {
            abi,
            areas: Areas::default(),
            backings: Backings::default(),
            objects: 0,
            serial,
            area_limit: AREA_LIMIT,
            lowest,
            raised: lowest.max(abi.lowest()),
            strings: Strings::default(),
            code: Span::default(),
            data: Span::default(),
            stack: 0,
            largest: 0,
            most: 0,
            break_start: 0,
            break_now: 0,
            read_executes: false,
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
    /// 分け合う所の全てに内容を置く。写す前に呼べば、写した後に初めて触れるページも同じ内容になる。
    ///
    /// # 契約
    /// - 拒む: 資源の上限と kome の失敗なら `End`
    /// - 後: 分け合う所の全てに内容がある @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.space — 前の部分を置いた後で止まる
    pub(crate) fn fill_shared(&mut self) -> Result<(), End> {
        for area in self.layout.areas.as_slice().iter().filter(|area| matches!(area.kind, Kind::Shared(_))) {
            self.space.fill(&(area.start..area.end), area.prot)?;
        }
        Ok(())
    }

    /// 約束した量のうち、写したプロセスと分け合わない所 (書ける対応づけ) の大きさ。
    pub(crate) fn committed(&self) -> u64 {
        let mut committed = 0_u64;
        for area in self.layout.areas.as_slice() {
            if !matches!(area.kind, Kind::Shared(_)) && area.prot.allows(Access::Write) {
                committed = committed.saturating_add(area.end.saturating_sub(area.start));
            }
        }
        committed
    }

    /// 共有の無名の対応づけごとの、番号と大きさと置いてある量。写したプロセスは同じ番号を持つ。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 共有の所それぞれの置いてある量 @test(processes_behave_like_linux)
    pub(crate) fn shared_resident(&self) -> Result<Vec<(SharedObject, u64, u64)>, End> {
        let mut found = Vec::new();
        for area in self.layout.areas.as_slice() {
            if let Kind::Shared(number) = area.kind {
                found.push((number, area.end.saturating_sub(area.start), self.space.resident_between(&(area.start..area.end))?));
            }
        }
        Ok(found)
    }

    /// 空のアドレス空間にプログラムを置き、その始まりと、実行ファイルのスタックの印を返す。番地の決まっていない実行ファイルは、
    /// 動的リンカと使うものは [`Abi::relocation_base`] に、使わないものと動的リンカは mmap と同じ所 (高い空き) に置く。
    ///
    /// # 契約
    /// - 拒む: 区画が重なるか番地の範囲に入らないなら `End::BadImage`、kome の失敗と資源の上限なら `End`
    /// - 後: 区画の内容と続く 0 のページがある。brk は実行ファイルの終わりをページへ切り上げた所 (動的リンカの無い、番地の
    ///   決まっていないものは [`Abi::relocation_base`]) から始まる @test(sort_orders_like_linux) @test(dynamic_programs_start_like_linux)
    /// - 失敗: 変えうる self — 途中まで置いて止まる
    pub(crate) fn place_program(&mut self, program: Program, sources: Sources) -> Result<(Start, StackMark), End> {
        let Program { main, interpreter } = program;
        let abi = self.layout.abi;
        let relative = main.addressing == Addressing::Relative;
        let at = match (relative, interpreter.is_some()) {
            (false, _) => None,
            (true, true) => Some(align_down(abi.relocation_base(), main.align)),
            (true, false) => Some(self.room_for(&main, main.align)?),
        };
        let main = self.put(main, at)?;
        self.layout.code = main.code;
        self.layout.data = main.data;
        self.layout.read_executes = read_executes(abi, main.stack);
        let top = page_up(if relative && interpreter.is_none() { abi.relocation_base() } else { main.end });
        (self.layout.break_start, self.layout.break_now) = (top, top);
        self.place_image(&main.segments, sources.main)?;
        let mut start = Start { first: main.entry, entry: main.entry, headers: main.headers, header_count: main.header_count, base: 0 };
        if let Some(interpreter) = interpreter {
            let at = match interpreter.addressing {
                Addressing::Fixed => None,
                Addressing::Relative => Some(self.room_for(&interpreter, 0)?),
            };
            // (AT_BASE は、番地 0 に当たる所)
            let base = at.map(|at| at.saturating_sub(interpreter.extent().start)).absent(Absent::Omitted, 0);
            let interpreter = self.put(interpreter, at)?;
            let taken = interpreter.extent();
            if self.layout.areas.overlaps(&(taken.start..taken.end)) {
                return Err(End::BadImage(Malformed::Overlap));
            }
            self.place_image(&interpreter.segments, sources.interpreter)?;
            start.first = interpreter.entry;
            start.base = base;
        }
        Ok((start, main.stack))
    }

    /// `image` の全ての区画が入る高い空きの先頭を、`align` の境へ下げた所 (Linux の load_elf_binary と同じく、空きは
    /// 区画の分だけ探してから下げる)。下げた先は、探した空きより低く、空いている。
    fn room_for(&self, image: &Image, align: u64) -> Result<u64, End> {
        let extent = image.extent();
        let found = self.free(extent.end.saturating_sub(extent.start)).ok_or(End::BadImage(Malformed::Segment))?;
        Ok(align_down(found, align))
    }

    /// `image` の最初の区画が `at` に来るようにずらす (`None` は番地の決まったもの)。
    fn put(&self, image: Image, at: Option<u64>) -> Result<Image, End> {
        let bias = at.map(|at| at.saturating_sub(image.extent().start)).absent(Absent::Omitted, 0);
        image.moved(bias, self.layout.abi).ok_or(End::BadImage(Malformed::Segment))
    }

    /// 空のアドレス空間に、イメージの区画 `segments` を置く。
    fn place_image(&mut self, segments: &[Segment], file: Option<u32>) -> Result<(), End> {
        for segment in segments {
            self.place_segment(segment, file)?;
        }
        Ok(())
    }

    /// 実行ファイルの区画を置く。
    fn place_segment(&mut self, segment: &Segment, file: Option<u32>) -> Result<(), End> {
        let start = segment.start;
        let middle = start.saturating_add(len64(segment.contents.len()));
        let end = middle.saturating_add(segment.zeroes);
        let prot = if self.layout.read_executes && segment.prot.allows(Access::Read) { segment.prot.with(Access::Execute) } else { segment.prot };
        if start < middle {
            self.space.place(&(start..middle), prot, &segment.contents)?.map_err(Abort::Limit)?;
            let kind = Kind::Object(self.layout.number());
            self.layout.areas.insert(Area { start, end: middle, prot, kind });
            if let Some(file) = file {
                self.layout.backings.set(&(start..middle), Backing { file, offset: segment.offset });
            }
        }
        if middle < end {
            self.layout.areas.insert(Area { start: middle, end, prot, kind: Kind::Private });
        }
        Ok(())
    }

    /// 最初のスタック `stack` を置く。`mark` は実行ファイルのスタックの印。
    ///
    /// # 契約
    /// - 拒む: 実行ファイルと重なるか資源の上限か kome の失敗なら `End`
    /// - 後: 文字列のページから 128 KiB 下から利用者の番地の終わりまでが下へ伸びるスタックで、内容がある @test(the_first_stack_is_the_one_linux_makes)
    /// - 失敗: 変えうる self — 置いた後で書けずに止まる
    pub(crate) fn place_stack(&mut self, stack: &Stack, mark: StackMark) -> Result<(), End> {
        let end = self.layout.abi.task_end();
        let wanted = page_down(stack.strings).saturating_sub(STACK_EXTRA);
        let start = wanted.max(end.saturating_sub(STACK_LIMIT)).min(page_down(stack.pointer));
        let runs = self.layout.read_executes || mark == StackMark::Executable;
        let prot = if runs { Prot::READ_WRITE_EXECUTE } else { Prot::READ_WRITE };
        if self.layout.areas.overlaps(&(start..end)) {
            return Err(End::BadImage(Malformed::Overlap));
        }
        self.layout.areas.insert(Area { start, end, prot, kind: Kind::Stack });
        self.layout.strings = Strings { at: stack.strings, arguments: stack.arguments, environment: stack.environment };
        self.layout.stack = stack.pointer;
        if self.copy_out(stack.pointer, &stack.bytes)? == stack.bytes.len() { Ok(()) } else { Err(state("置いたばかりのスタックへ書けない")) }
    }

    /// 引数の権限の旗を、このプロセスの権限にする。
    const fn asked(&self, bits: u32) -> Prot {
        if self.layout.read_executes && bits & PROT_READ != 0 { protection(bits | PROT_EXEC) } else { protection(bits) }
    }

    /// 触れるまで内容を置かないメモリとして見る。スタックは伸びる。
    #[flux_rs::spec(fn(&mut Self) -> Demand<R, Growing>)]
    const fn demand(&mut self) -> Demand<'_, R, Growing> {
        Demand { space: self.space.again(), areas: &mut self.layout.areas, grow: Growing { raised: self.layout.raised } }
    }

    /// 内容を置いていない番地 `at` への `access` を、できるなら許されるようにする: スタックの下ならそこまで伸ばし、使われていて
    /// 権限もあれば、周りに 0 のページを置く。やり直せるかを返す。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 使われていて権限もある番地なら、そのページに内容を置いて真。Linux がシグナルにする番地なら偽 @test(memory_calls_match_linux) @test(faults_end_with_the_same_signal_as_linux)
    /// - 失敗: 変えうる self — 伸ばした後で資源が尽きる
    #[flux_rs::spec(fn(&mut Self, u64, Access) -> Result<bool, End>)]
    pub(crate) fn touch(&mut self, at: u64, access: Access) -> Result<bool, End> {
        Ok(self.demand().touch(at, access)?)
    }

    /// 番地 `at` が、使っている区画の中か、内容を置いたページにあるか。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: (区画の中か, 内容を置いてある) @test(handlers_run_like_linux)
    pub(crate) fn presence(&mut self, at: u64) -> Result<(bool, bool), End> {
        let mapped = self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at);
        let present = mapped && self.space.read(at, &mut [0])?;
        Ok((mapped, present))
    }

    /// 内容を置いてあるバイト数。
    pub(crate) fn resident(&self) -> Result<u64, End> {
        Ok(self.space.resident()?)
    }

    /// 対応づけた量。
    fn mapped_bytes(&self) -> u64 {
        let mut size = 0u64;
        for area in self.layout.areas.as_slice() {
            size = size.saturating_add(area.end.saturating_sub(area.start));
        }
        size
    }

    /// `/proc/<番号>/status` に出るメモリの量と、命令の区画をページの境まで広げた長さ。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応づけた量を権限で分けた量と、置いた量と、これまでの最大と、置いた所を引くページ表の量 @test(processes_behave_like_linux)
    pub(crate) fn sizes(&self) -> Result<(Sizes, u64), End> {
        let mut sizes = Sizes { largest: self.layout.largest, most: self.layout.most, ..Sizes::default() };
        let mut ranges = Vec::new();
        for area in self.layout.areas.as_slice() {
            let shared = matches!(area.kind, Kind::Shared(_));
            sizes.add(Mapped {
                length: area.end.saturating_sub(area.start),
                writable: area.prot.allows(Access::Write),
                executable: area.prot.allows(Access::Execute),
                stack: area.kind == Kind::Stack,
                shared,
            });
            for placed in self.space.placed_between(&(area.start..area.end))? {
                let held = placed.end.saturating_sub(placed.start);
                if shared {
                    sizes.shared = sizes.shared.saturating_add(held);
                } else {
                    sizes.own = sizes.own.saturating_add(held);
                }
                ranges.push(placed);
            }
        }
        sizes.tables = tables(&ranges);
        let code = self.layout.code;
        let text = page_up(code.end).saturating_sub(page_down(code.start));
        Ok((sizes, text))
    }

    /// `/proc/<番号>/stat` に出るメモリの様子。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応づけた量と置いたページの数と、始めに置いた所 @test(processes_behave_like_linux)
    pub(crate) fn measures(&self) -> Result<Measures, End> {
        let resident = self.resident()? / PAGE_BYTES;
        let Strings { at, arguments, environment } = self.layout.strings;
        let (code, data, stack, heap) = (self.layout.code, self.layout.data, self.layout.stack, self.layout.break_start);
        let mut size = 0u64;
        for area in self.layout.areas.as_slice() {
            size = size.saturating_add(area.end.saturating_sub(area.start));
        }
        let middle = at.saturating_add(arguments);
        let arguments = Span { start: at, end: middle };
        let environment = Span { start: middle, end: middle.saturating_add(environment) };
        Ok(Measures { size, resident, code, data, stack, heap, arguments, environment })
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から読めた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 失敗: 変えうる out, self — 前の部分を読んだ後で止まる
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, End>)]
    pub(crate) fn copy_in(&mut self, at: u64, out: &mut [u8]) -> Result<usize, End> {
        if self.layout.abi.reaches(at, len64(out.len())) { Ok(self.demand().copy_in(at, out)?) } else { Ok(0) }
    }

    /// 引数の文字列のあった所の内容と、引数の並びのバイト数。内容は引数の先頭から環境の終わりまでで、触れられない番地があればその手前まで。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 今のメモリの内容 (ゲストが書き換えていればその内容) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — スタックを伸ばした後で止まる
    pub(crate) fn argument_strings(&mut self) -> Result<(Vec<u8>, usize), End> {
        let Strings { at, arguments, environment } = self.layout.strings;
        let mut area = vec![0; usize::try_from(arguments.saturating_add(environment)).map_err(|_| state("引数の並びが大きすぎる"))?];
        let read = self.copy_in(at, &mut area)?;
        area.truncate(read);
        Ok((area, usize::try_from(arguments).map_err(|_| state("引数の並びが大きすぎる"))?))
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から書けた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<usize, End>)]
    pub(crate) fn copy_out(&mut self, at: u64, data: &[u8]) -> Result<usize, End> {
        if self.layout.abi.reaches(at, len64(data.len())) { Ok(self.demand().copy_out(at, data)?) } else { Ok(0) }
    }

    /// 端 `edges` のうち、使われている範囲の途中にあるものの数だけ範囲を増やしても、上限に収まるか。
    ///
    /// # 契約
    /// - 後: 切った後の数が上限以下なら真 @test(sake-linux mman::tests::the_number_of_areas_is_limited)
    fn can_split(&self, edges: [u64; 2]) -> bool {
        let cuts = edges.into_iter().filter(|edge| self.layout.areas.at_or_above(*edge).is_some_and(|area| area.start < *edge)).count();
        cuts == 0 || self.layout.areas.count().saturating_add(cuts) <= self.layout.area_limit
    }

    /// `start` から `end` までを空ける。
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), Failure>)]
    fn remove(&mut self, start: u64, end: u64) -> Result<(), Failure> {
        // 途中を抜く (両端が同じ範囲の中) ときだけ、範囲の数が増える。
        let hole = self.layout.areas.at_or_above(start).is_some_and(|area| area.start < start && end < area.end);
        if hole && self.layout.areas.count() >= self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        self.layout.largest = self.layout.largest.max(self.mapped_bytes());
        self.layout.most = self.layout.most.max(self.resident()?);
        self.space.unmap(&(start..end))?.map_err(no_memory)?;
        self.layout.areas.remove(&(start..end));
        self.layout.backings.clear(&(start..end));
        Ok(())
    }

    /// munmap(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でない、範囲が利用者の番地を超える、長さが 0 なら EINVAL
    /// - 後: 範囲には何も対応していない。初めから何も無くてもよい @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 途中で資源が尽きる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<u64, Failure>)]
    pub(crate) fn unmap(&mut self, at: u64, len: u64) -> Result<u64, Failure> {
        let (start, limit) = (self.layout.abi.untagged(at), self.layout.abi.task_end());
        if page_down(start) != start || start > limit || len > limit.wrapping_sub(start) || len == 0 {
            return Err(Errno::Invalid.into());
        }
        self.remove(start, start.saturating_add(page_up(len)))?;
        Ok(0)
    }

    /// mprotect(2)。
    ///
    /// # 契約
    /// - 拒む: `at` がページの境でないか知らない権限なら EINVAL、範囲に対応の無い所があるか、機械のメモリより多くを書けるようにすれば ENOMEM、伸びる端までの変更なら扱わない使い方
    /// - 後: 範囲の権限は `rights` のもの @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 断る所の前までは変わっている (Linux と同じ) @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<u64, Failure>)]
    pub(crate) fn protect(&mut self, at: u64, len: u64, rights: u64) -> Result<u64, Failure> {
        let bits = low32(rights);
        let growing = bits & (PROT_GROWSDOWN | PROT_GROWSUP);
        if growing == PROT_GROWSDOWN | PROT_GROWSUP {
            return Err(Errno::Invalid.into());
        }
        let start = self.layout.abi.untagged(at);
        if page_down(start) != start {
            return Err(Errno::Invalid.into());
        }
        if len == 0 {
            return Ok(0);
        }
        // 長さをページへ切り上げると 64 ビットを溢れる範囲は、権限を見る前に断られる。
        let Some(end) = start.checked_add(page_up(len)).filter(|_| len <= page_down(u64::MAX)) else { return Err(Errno::NoMemory.into()) };
        let bits = bits & !growing;
        if u64::from(low32(rights)) != rights || bits & !(PROT_READ | PROT_WRITE | PROT_EXEC | PROT_SEM) != 0 {
            return Err(Errno::Invalid.into());
        }
        if growing != 0 {
            return Err(Failure::Unsupported(Case::GrowingProtection));
        }
        if !self.can_split([start, end]) {
            return Err(Errno::NoMemory.into());
        }
        let prot = self.asked(bits);
        // 一つの範囲の、新しく書けるようにする部分が機械のメモリより多ければ、その前で止まる。
        let too_large = self.layout.areas.as_slice().iter().find(|area| {
            let part = area.end.min(end).saturating_sub(area.start.max(start));
            area.kind == Kind::Private && prot.allows(Access::Write) && !area.prot.allows(Access::Write) && part > MACHINE_MEMORY
        });
        let reach = too_large.map(|area| area.start.max(start)).absent(Absent::NotFound, end);
        let covered = self.layout.areas.protect(&(start..reach), prot);
        if covered > start {
            self.space.protect(&(start..covered), prot)?.map_err(|resource| Failure::from(Abort::Limit(resource)))?;
        }
        if covered < end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// madvise(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と境でない番地は EINVAL、root だけの番号は EPERM、対応の無い所があれば (他の所には効いた後で) ENOMEM、無名の自分だけでない所への `MADV_FREE` は EINVAL
    /// - 後: `MADV_DONTNEED` の無名の自分だけの所は、次に読めば 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 断る所の前までは捨てている (Linux と同じ)
    pub(crate) fn advise_memory(&mut self, at: u64, len: u64, number: u32) -> Result<u64, Failure> {
        let advice = remap::advice(number)?;
        let range = remap::advised(Stretch { at: self.layout.abi.untagged(at), length: len }, self.layout.abi.longs())?;
        if range.is_empty() {
            return Ok(0);
        }
        match advice {
            Advice::Privileged => return Err(Errno::NotPermitted.into()),
            Advice::Unheld => return Err(Failure::Unsupported(Case::MemoryAdvice)),
            Advice::Hint | Advice::Discard | Advice::Lazy => {}
        }
        let (mut reached, mut hole) = (range.start, false);
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start < range.end && reached < range.end) {
            hole |= area.start > reached;
            let part = area.start.max(reached)..area.end.min(range.end);
            match (advice, area.kind) {
                (Advice::Discard, Kind::Private | Kind::Unreserved | Kind::Stack) => self.space.unmap(&part)?.map_err(no_memory)?,
                (Advice::Discard, Kind::Object(_)) => return Err(Failure::Unsupported(Case::MemoryAdvice)),
                (Advice::Lazy, Kind::Object(_) | Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_)) => return Err(Errno::Invalid.into()),
                // (分け合う所とファイルの所は、捨てても同じ内容がまた読める)
                (Advice::Discard, Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_)) | (Advice::Lazy, Kind::Private | Kind::Unreserved | Kind::Stack) | (Advice::Hint | Advice::Privileged | Advice::Unheld, _) => {}
            }
            reached = part.end;
        }
        if hole || reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// msync(2)。分け合うファイルの書ける対応づけは無いので、書き戻すものは無い。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か境でない番地は EINVAL、対応の無い所があれば ENOMEM
    /// - 後: 0 @test(processes_behave_like_linux)
    pub(crate) fn sync_memory(&self, at: u64, len: u64, flags: u32) -> Result<u64, Failure> {
        let range = remap::synced(Stretch { at: self.layout.abi.untagged(at), length: len }, flags, self.layout.abi.longs())?;
        let mut reached = range.start;
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start <= reached && reached < range.end) {
            reached = area.end;
        }
        if reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// mremap(2)。
    ///
    /// # 契約
    /// - 拒む: 引数は [`remap::remapped`]、今の番地に対応が無いか一つの範囲を超えれば EFAULT、その場で伸ばせず動かせないなら ENOMEM
    /// - 後: 置いた番地。内容は前のもので、伸びた所は 0 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 行き先を空けた後で資源が尽きる
    pub(crate) fn remap(&mut self, asked: Asked) -> Result<u64, Failure> {
        let asked = Asked { old: Stretch { at: self.layout.abi.untagged(asked.old.at), ..asked.old }, ..asked };
        let limit = self.layout.abi.task_end();
        let Remap { old, length, place } = remap::remapped(asked, Bounds { word: self.layout.abi.longs(), end: limit })?;
        let Some(area) = self.layout.areas.at_or_above(old.at).filter(|area| area.start <= old.at) else { return Err(Errno::BadAddress.into()) };
        let end = old.at.saturating_add(old.length);
        if matches!(place, Place::Here | Place::Anywhere) && old.length >= length {
            if end > limit {
                return Err(Errno::Invalid.into());
            }
            if old.length > length {
                self.remove(old.at.saturating_add(length), end)?;
            }
            return Ok(old.at);
        }
        match area.kind {
            Kind::Private | Kind::Unreserved => {}
            Kind::Shared(_) if old.length == 0 => return Err(Failure::Unsupported(Case::Remapping)),
            Kind::Stack | Kind::Object(_) | Kind::Shared(_) | Kind::Absent(_) | Kind::Shown(_) => return Err(Failure::Unsupported(Case::Remapping)),
        }
        if old.length == 0 {
            return Err(Errno::Invalid.into());
        }
        if end > area.end {
            return Err(Errno::BadAddress.into());
        }
        if area.kind == Kind::Private && area.prot.allows(Access::Write) && length.saturating_sub(old.length) > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        if self.layout.areas.count() >= self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        let grown = old.at.saturating_add(length);
        let start = match place {
            Place::Here | Place::Anywhere if end == area.end && grown <= limit && self.is_clear(end, grown) => {
                self.layout.areas.insert(Area { start: end, end: grown, prot: area.prot, kind: area.kind });
                return Ok(old.at);
            }
            Place::Here => return Err(Errno::NoMemory.into()),
            Place::Anywhere => self.place_for(0, length, true)?,
            Place::At(to) => {
                let to = self.fixed(to, length)?;
                self.remove(to, to.saturating_add(length))?;
                to
            }
            Place::Beside => return Err(Failure::Unsupported(Case::Remapping)),
        };
        self.move_pages(old.at..old.at.saturating_add(old.length.min(length)), start, area.prot)?;
        self.layout.areas.insert(Area { start, end: start.saturating_add(length), prot: area.prot, kind: area.kind });
        self.remove(old.at, end)?;
        Ok(start)
    }

    /// `from` に置いてある内容を `to` からの同じ所へ写す。`from` の権限は読めるものになる (呼ぶ側がすぐに外す)。
    fn move_pages(&mut self, from: Range<u64>, to: u64, prot: Prot) -> Result<(), Failure> {
        let readable = self.asked(PROT_READ);
        for placed in self.space.placed_between(&from)? {
            self.space.protect(&placed, readable)?.map_err(no_memory)?;
            let mut at = placed.start;
            while at < placed.end {
                let next = placed.end.min(at.saturating_add(MOVED_PIECE));
                let mut contents = vec![0; usize::try_from(next.saturating_sub(at)).map_err(|_| Errno::NoMemory)?];
                if !self.space.read(at, &mut contents)? {
                    return Err(state("対応を移すページが読めない").into());
                }
                let target = to.saturating_add(at.saturating_sub(from.start));
                self.space.place(&(target..target.saturating_add(next.saturating_sub(at))), prot, &contents)?.map_err(no_memory)?;
                at = next;
            }
        }
        Ok(())
    }

    /// mmap2(2) の、ファイルの無いマッピング。`file` は、引数の記述子が開いていればその向き。
    ///
    /// # 契約
    /// - 拒む: Linux と同じ順に、開いていない記述子なら EBADF、長さが 0 か正しくない種類・番地なら EINVAL、低すぎる番地なら EPERM、上書きしない指定で塞がっていれば EEXIST、空きか資源が無いか、機械のメモリより多くを書けるようにすれば ENOMEM、標準の入出力なら [`refused_pipe`] の答え。大きなページ・メモリに留める・下へ伸びる指定は扱わない使い方
    /// - 後: `bits` の権限の 0 のページを置いた番地。決まった番地が errno の値と同じなら、何も置かずにその値 @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 決まった番地へ置くとき、前の対応を外した後で資源が尽きる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u32, u32, Option<Direction>) -> Result<u64, Failure>)]
    pub(crate) fn map(&mut self, hint: u64, len: u64, bits: u32, flags: u32, file: Option<Direction>) -> Result<u64, Failure> {
        let mut anonymous = flags & MAP_ANONYMOUS != 0;
        if let Some(Direction::Device { zero, reads, writes, shifted }) = file && !anonymous {
            if !reads || (flags & MAP_TYPE == MAP_SHARED && bits & PROT_WRITE != 0 && !writes) {
                return Err(Errno::Access.into());
            }
            if !zero {
                return Err(Errno::NoDevice.into());
            }
            // (実行できる対応づけは、装置の置かれた所の設定による)
            // (分け合う対応づけは、指した位置から先が無いと読めないので、位置を指すものは扱わない)
            if bits & PROT_EXEC != 0 || (shifted && flags & MAP_TYPE == MAP_SHARED) {
                return Err(Failure::Unsupported(Case::FileMapping));
            }
            anonymous = true;
        }
        if !anonymous && file.is_none() {
            return Err(Errno::BadDescriptor.into());
        }
        if anonymous && flags & MAP_HUGETLB != 0 {
            return Err(Failure::Unsupported(Case::HugePages));
        }
        if len == 0 {
            return Err(Errno::Invalid.into());
        }
        if self.layout.areas.count() > self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        let bytes = page_up(len);
        let replaces = flags & MAP_FIXED_NOREPLACE == 0;
        let chosen = flags & MAP_FIXED != 0 || !replaces;
        if bytes > self.layout.abi.longest(self.layout.lowest) {
            return Err(Errno::NoMemory.into());
        }
        // カーネルの中で失敗を表す値 (-4095 から -1) と同じ番地は、失敗として、そのままゲストへ返る。
        if chosen && hint > ERRORS {
            return Ok(hint);
        }
        let start = if chosen { self.fixed(hint, bytes)? } else { self.place_for(hint, bytes, flags & MAP_TYPE != MAP_SHARED)? };
        let end = start.saturating_add(bytes);
        let occupied = self.layout.areas.overlaps(&(start..end));
        if !replaces && occupied {
            return Err(Errno::Exists.into());
        }
        if flags & MAP_LOCKED != 0 {
            return Err(Failure::Unsupported(Case::Locked));
        }
        let kind = flags & MAP_TYPE;
        if let Some(direction) = file.filter(|_| !anonymous) {
            return Err(refused_pipe(direction, kind, bits));
        }
        if kind != MAP_SHARED && kind != MAP_PRIVATE {
            return Err(Errno::Invalid.into());
        }
        if flags & MAP_GROWSDOWN != 0 {
            return Err(if kind == MAP_SHARED { Errno::Invalid.into() } else { Failure::Unsupported(Case::GrowsDown) });
        }
        let (prot, reserves) = (self.asked(bits), flags & MAP_NORESERVE == 0);
        if reserves && (kind == MAP_SHARED || prot.allows(Access::Write)) && bytes > MACHINE_MEMORY {
            return Err(Errno::NoMemory.into());
        }
        if occupied {
            self.remove(start, end)?;
        }
        let kind = match kind {
            MAP_SHARED => Kind::Shared(SharedObject { maker: self.layout.serial, number: self.layout.number() }),
            _ if reserves => Kind::Private,
            _ => Kind::Unreserved,
        };
        self.layout.areas.insert(Area { start, end, prot, kind });
        Ok(start)
    }

    /// 普通のファイルの `MAP_PRIVATE`。`part` は指した位置からのファイルの内容 (`len` を超えた分は使わない)。内容の最後の
    /// ページの残りは 0 で、内容の無いページに触れると SIGBUS になる。内容は対応づけた時のもの (Linux は、書く前の
    /// ページに後のファイルの変更が見えることがあるが、POSIX はどちらも許す)。
    ///
    /// # 契約
    /// - 拒む: 長さと番地と権限は [`ProcessMemory::map`] と同じ。大きなページの指定は EINVAL
    /// - 後: 置いた番地 @test(file_mappings_match_linux)
    /// - 失敗: 変えうる self — 場所を取った後で資源が尽きる @test(file_mappings_match_linux)
    #[flux_rs::spec(fn(&mut Self, FileMap, Option<u32>, &[u8]) -> Result<u64, Failure>)]
    pub(crate) fn map_file(&mut self, request: FileMap, mapped: Option<u32>, part: &[u8]) -> Result<u64, Failure> {
        let FileMap { at, len, bits, flags, .. } = request;
        if flags & MAP_HUGETLB != 0 {
            return Err(Errno::Invalid.into());
        }
        // 場所と権限の決まりは、自分だけの無名の対応づけと同じ。
        let start = self.map(at, len, bits, flags | MAP_ANONYMOUS, None)?;
        if start > ERRORS {
            return Ok(start);
        }
        let end = start.saturating_add(page_up(len));
        let shown = page_up(len64(part.len())).min(end.saturating_sub(start));
        let middle = start.saturating_add(shown);
        let prot = self.asked(bits);
        self.remove(start, end)?;
        let number = self.layout.number();
        if start < middle {
            let length = usize::try_from(shown).map_err(|_| Errno::NoMemory)?;
            let mut contents: Vec<u8> = part.iter().copied().take(length).collect();
            contents.resize(length, 0);
            self.space.place(&(start..middle), prot, &contents)?.map_err(Abort::Limit)?;
            self.layout.areas.insert(Area { start, end: middle, prot, kind: Kind::Object(number) });
        }
        if middle < end {
            self.layout.areas.insert(Area { start: middle, end, prot, kind: Kind::Absent(number) });
        }
        // (ファイルの終わりより後のページも、対応の並びではそのファイルの所)
        if let Some(file) = mapped {
            self.layout.backings.set(&(start..end), Backing { file, offset: request.offset });
        }
        Ok(start)
    }

    /// `at` への `access` の失敗が、ファイルの終わりより後のページに触れたものか (SIGBUS)。
    ///
    /// # 契約
    /// - 後: 内容の無いファイルのページで、権限がある番地なら真 @test(file_mappings_match_linux)
    #[must_use]
    pub(crate) fn past_file(&self, at: u64, access: Access) -> bool {
        self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at && matches!(area.kind, Kind::Absent(_)) && area.prot.allows(access))
    }

    /// `start` から `end` までと、その上のスタックの下の隙間が空いているか。
    ///
    /// # 契約
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならなければ真 @test(memory_calls_match_linux)
    fn is_clear(&self, start: u64, end: u64) -> bool {
        self.layout.areas.at_or_above(start).is_none_or(|area| end <= area.guarded_start(GUARD_GAP))
    }

    /// 決まった番地 `start` を確かめる。
    const fn fixed(&self, start: u64, bytes: u64) -> Result<u64, Failure> {
        if start.saturating_add(bytes) > self.layout.abi.task_end() {
            return Err(Failure::Errno(Errno::NoMemory));
        }
        if page_down(start) != start {
            return Err(Failure::Errno(Errno::Invalid));
        }
        if start < self.layout.lowest {
            return Err(Failure::Errno(Errno::NotPermitted));
        }
        Ok(start)
    }

    /// `bytes` バイトが入る空き。上から下へ探し、無ければ下から上へ探す。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ `None`
    /// - 後: 使われている所にも、スタックの下の隙間にも重ならない先頭 @test(memory_calls_match_linux)
    fn free(&self, bytes: u64) -> Option<u64> {
        let areas = self.layout.areas.as_slice();
        highest_gap(areas, &(SEARCH_LOWEST..self.layout.abi.mmap_base()), Wanted { len: bytes, gap: GUARD_GAP }).or_else(|| lowest_gap(areas, &(self.layout.abi.bottom_up_base()..self.layout.abi.task_end()), Wanted { len: bytes, gap: GUARD_GAP }))
    }

    /// 望む番地 `hint` (0 なら無し) から、`bytes` バイトを置く番地を決める。`private` は、このプロセスだけのページか。
    ///
    /// # 契約
    /// - 拒む: 入る空きが無ければ ENOMEM
    /// - 後: 望む番地が空いていればそのページ、そうでなければ最も高い空き。望む番地が無く、大きなページの倍数の長さなら、その境に揃える @test(sake-linux mman::tests::arm64_places_memory_where_linux_does)
    fn place_for(&self, hint: u64, bytes: u64, private: bool) -> Result<u64, Failure> {
        let limit = self.layout.abi.task_end();
        let hint = page_down(hint);
        if hint != 0 {
            let start = hint.max(self.layout.raised);
            let end = start.saturating_add(bytes);
            if end <= limit && self.is_clear(start, end) {
                return Ok(start);
            }
        }
        let huge = self.layout.abi.huge_page().filter(|huge| hint == 0 && private && bytes.checked_rem(*huge) == Some(0));
        huge.and_then(|huge| self.free(bytes.checked_add(huge)?).map(|start| highest_aligned(start, huge)))
            .or_else(|| self.free(bytes))
            .ok_or(Failure::Errno(Errno::NoMemory))
            .and_then(|start| if start < self.layout.lowest { Err(Failure::Errno(Errno::NotPermitted)) } else { Ok(start) })
    }

    /// brk(2)。置けなければ今の値を返す (失敗を表す値は無い)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 動かせれば `to`、動かせなければ今までの値 (縮める範囲に何も置かれていない場合も)。広げた所は 0 @test(memory_calls_match_linux)
    /// - 失敗: 変えうる self — 外すか置く途中で止まる @test(memory_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, End>)]
    pub(crate) fn set_break(&mut self, to: u64) -> Result<u64, End> {
        let now = self.layout.break_now;
        if to < self.layout.break_start {
            return Ok(now);
        }
        let (old, new) = (page_up(self.layout.break_now), page_up(to));
        if new < old {
            // 縮める先に何も置かれていなければ (munmap で外した後)、Linux は断る。
            if self.is_clear(new, old) {
                return Ok(now);
            }
            match self.remove(new, old) {
                Ok(()) => {}
                Err(Failure::Errno(_)) => return Ok(now),
                Err(Failure::End(end)) => return Err(end),
                Err(Failure::Unsupported(_) | Failure::Killed(_) | Failure::Waits(_)) => return Err(state("対応を外すだけの操作が扱えない使い方になった")),
            }
        } else if new > old {
            let reach = new.saturating_add(PAGE_BYTES);
            let blocked = new > self.layout.abi.task_end() || !self.is_clear(old, reach);
            if blocked || new.saturating_sub(old) > MACHINE_MEMORY || self.layout.areas.count() > self.layout.area_limit {
                return Ok(now);
            }
            self.layout.areas.insert(Area { start: old, end: new, prot: self.asked(PROT_READ | PROT_WRITE), kind: Kind::Private });
        }
        self.layout.break_now = to;
        Ok(to)
    }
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

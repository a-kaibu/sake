//! メモリの管理の、本物の Linux と比べにくい所の試験 (置ける数の上限)。残りは tests/native.rs が本物と比べる。

use crate::program::Sources;
use super::{Failure, MACHINE_MEMORY, Layout, ProcessMemory, read_executes};
use crate::abi::Abi;
use crate::elf::{Addressing, Image, Program, Segment, StackMark};
use crate::errno::Errno;
use sake_linux_core::limits::{Limit, STACK, StackLimit, UNLIMITED};
use kome::{InstanceId, Kernel, Limits, ProcessId};
use proptest::prelude::*;
use sake_process::space::{PAGE_BYTES, Spaces};
use sake_guestmem::region::VecRegion;

const PAGE: u64 = PAGE_BYTES;

/// 何も置いていないプロセス。
struct Empty {
    spaces: Spaces<VecRegion>,
    process: ProcessId,
    layout: Layout,
}

impl Empty {
    fn new(abi: Abi) -> Empty {
        let (kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
        let mut spaces = Spaces::new(kernel, VecRegion::default()).unwrap();
        let process = spaces.create(abi.width()).unwrap();
        let mut layout = Layout::new(abi, abi.lowest(), 0, StackLimit::default());
        // (0x40_0000 で終わるプログラムがあった所)
        (layout.break_start, layout.break_now) = (0x40_0000, 0x40_0000);
        Empty { spaces, process, layout }
    }

    fn memory(&mut self) -> ProcessMemory<'_, VecRegion> {
        ProcessMemory { space: self.spaces.of(self.process), layout: &mut self.layout }
    }
}

/// 自分だけの 0 のページを、決まった番地に置く。
const FIXED: u32 = 0x32;

#[test]
fn the_number_of_areas_is_limited() {
    let mut empty = Empty::new(Abi::I386);
    let mut memory = empty.memory();
    memory.layout.area_limit = 3;
    let refused = Err(Failure::Errno(Errno::NoMemory));
    let base = 0x5000_0000;
    assert_eq!(memory.map(base, 9 * PAGE, 3, FIXED, None), Ok(base));
    // 途中の権限を変えると三つになり、上限までなら通る。
    assert_eq!(memory.protect(base + 4 * PAGE, PAGE, 1), Ok(0));
    assert_eq!(memory.layout.areas.count(), 3);
    assert_eq!(memory.protect(base + PAGE, PAGE, 1), refused);
    assert_eq!(memory.unmap(base + PAGE, PAGE), refused);
    assert_eq!(memory.layout.areas.count(), 3);
    // 端を外すのは数を増やさない。
    assert_eq!(memory.unmap(base, PAGE), Ok(0));
    // 上限を超えた後 (Linux は、上限ちょうどまでは新しい範囲を断らない) は、新しい範囲も置けない。
    assert_eq!(memory.map(base + 0x10_0000, PAGE, 1, FIXED, None), Ok(base + 0x10_0000));
    assert_eq!(memory.map(base + 0x20_0000, PAGE, 1, FIXED, None), refused);
    assert_eq!(memory.set_break(0x41_0000), Ok(0x40_0000));
}

#[test]
fn only_old_i386_programs_run_what_they_read() {
    let marks = [StackMark::Absent, StackMark::Executable, StackMark::Data];
    assert_eq!(marks.map(|mark| read_executes(Abi::I386, mark)), [true, false, false]);
    assert_eq!(marks.map(|mark| read_executes(Abi::Arm64, mark)), [false; 3]);
}

/// 本物の Arm64 の Linux 7.0 (`setarch -R`) で測った置き場所。本物は、上の端に vDSO の 8 ページを先に置いている。
/// 量を数えるマッピングは、機械のメモリより多くを一度に書けるようにすると断られ、断られれば何も変わらない。
#[test]
fn more_than_the_machine_has_is_refused() {
    let refused = Err(Failure::Errno(Errno::NoMemory));
    let mut empty = Empty::new(Abi::Arm64);
    let mut memory = empty.memory();
    let (own, more) = (FIXED & !0x10, MACHINE_MEMORY + PAGE);
    assert_eq!(memory.map(0x8000, PAGE, 1, FIXED, None), Ok(0x8000));
    assert_eq!(memory.map(0, more, 3, own, None), refused);
    assert_eq!(memory.map(0x8000, more, 3, FIXED, None), refused);
    assert_eq!(memory.layout.areas.count(), 1);
    // 共有のものは、書けなくても数える。
    assert_eq!(memory.map(0, more, 0, own & !3 | 1, None), refused);
    let reserved = memory.map(0, more, 3, own | 0x4000, None).unwrap();
    assert_eq!(memory.protect(reserved, more, 1), Ok(0));
    assert_eq!(memory.protect(reserved, more, 3), Ok(0));
    let closed = memory.map(0, more, 0, own, None).unwrap();
    assert_eq!(memory.protect(closed, more, 3), refused);
    assert_eq!(memory.protect(closed, MACHINE_MEMORY, 3), Ok(0));
    let start = memory.layout.break_start;
    assert_eq!(memory.set_break(start + more), Ok(start));
    assert_eq!(memory.set_break(start + MACHINE_MEMORY), Ok(start + MACHINE_MEMORY));
}

#[test]
fn arm64_places_memory_where_linux_does() {
    let mut empty = Empty::new(Abi::Arm64);
    let mut memory = empty.memory();
    let (own, base) = (FIXED & !0x10, 0xFFFF_F800_0000);
    assert_eq!(memory.map(base - 8 * PAGE, 8 * PAGE, 1, FIXED, None), Ok(base - 8 * PAGE));
    assert_eq!(memory.map(0, 0x4000, 3, own, None), Ok(0xFFFF_F7FF_4000));
    assert_eq!(memory.map(0x1000, PAGE, 3, FIXED, None), Err(Failure::Errno(Errno::NotPermitted)));
    assert_eq!(memory.map(0x8000, PAGE, 3, FIXED, None), Ok(0x8000));
    // 低すぎる望みは、置ける最も低い番地まで上げる。そこが塞がっていれば、上から探す。
    assert_eq!(memory.map(0x1000, PAGE, 3, own, None), Ok(0xFFFF_F7FF_3000));
    assert_eq!(memory.map(0xF_FFFF_FFFF_F000, PAGE, 3, own, None), Ok(0xFFFF_F7FF_2000));
    assert_eq!(memory.map(0x5A00_5000_0000_0000, PAGE, 3, own, None), Ok(0xFFFF_F7FF_1000));
    assert_eq!(memory.map(0x5A00_5000_0000_0000, PAGE, 3, FIXED, None), Err(Failure::Errno(Errno::NoMemory)));
    assert_eq!(memory.map(0, 0x7FFF_FFFF_FFFF, 0, own, None), Ok(0x7FFF_F7E0_0000));
    assert_eq!(memory.map(0, u64::MAX, 0, own, None), Err(Failure::Errno(Errno::NoMemory)));
    // 決まった番地が errno の値と同じなら、その値が返る。
    let answers = [(u64::MAX, PAGE), (u64::MAX - 0xFFE, PAGE), (u64::MAX - 0xFFF, PAGE), (u64::MAX, 1 << 48), (0, (1 << 48) - 0x7FFF)].map(|(at, len)| memory.map(at, len, 0, FIXED, None));
    assert_eq!(answers, [Ok(u64::MAX), Ok(u64::MAX - 0xFFE), Err(Failure::Errno(Errno::NoMemory)), Err(Failure::Errno(Errno::NoMemory)), Err(Failure::Errno(Errno::NoMemory))]);
    assert_eq!(memory.map(0, (1 << 48) - 0x8000, 0, FIXED, None), Err(Failure::Errno(Errno::NotPermitted)));
    assert_eq!(memory.unmap(0x5A00_FFFF_F7FF_4000, 0x4000), Ok(0));
    assert_eq!(memory.map(0, 0x4000, 3, own, None), Ok(0xFFFF_F7FF_4000));
}

/// 模型と比べる窓のページ数。
const WINDOW: usize = 24;
/// 窓の先頭。
const BASE: u64 = 0x5000_0000;

/// ゲストの一つの操作。`at` は窓の中のページ、`pages` はページ数。
#[derive(Clone, Copy, Debug)]
enum Operation {
    Map { at: usize, pages: usize, rights: u32, shared: bool, replaces: bool },
    Unmap { at: usize, pages: usize },
    Protect { at: usize, pages: usize, rights: u64 },
    Write { at: usize, byte: u8 },
}

fn operations() -> impl Strategy<Value = Vec<Operation>> {
    let span = || (0..WINDOW, 1_usize..6).prop_map(|(at, pages)| (at, pages.min(WINDOW.saturating_sub(at))));
    let one = prop_oneof![
        (span(), 0_u32..8, any::<bool>(), any::<bool>()).prop_map(|((at, pages), rights, shared, replaces)| Operation::Map { at, pages, rights, shared, replaces }),
        span().prop_map(|(at, pages)| Operation::Unmap { at, pages }),
        (span(), 0_u64..8).prop_map(|((at, pages), rights)| Operation::Protect { at, pages, rights }),
        (0..WINDOW, any::<u8>()).prop_map(|(at, byte)| Operation::Write { at, byte }),
    ];
    prop::collection::vec(one, 1..24)
}

/// 窓の一ページの模型。
#[derive(Clone, Copy, Debug)]
struct Page {
    rights: u64,
    /// 先頭のバイト。
    first: u8,
}

fn length(pages: usize) -> u64 {
    u64::try_from(pages).unwrap().saturating_mul(PAGE)
}

fn address(page: usize) -> u64 {
    BASE.saturating_add(length(page))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな順で置く・外す・権限を変える・書くをしても、答えと、各ページの読み書きできるかと内容は、ページの並びの模型と同じ。
    #[test]
    fn mappings_behave_like_a_table_of_pages(operations in operations()) {
        let mut empty = Empty::new(Abi::I386);
        let mut memory = empty.memory();
        let mut model: [Option<Page>; WINDOW] = [None; WINDOW];
        for operation in operations {
            match operation {
                Operation::Map { at, pages, rights, shared, replaces } => {
                    // (MAP_PRIVATE か MAP_SHARED、無名、MAP_FIXED か MAP_FIXED_NOREPLACE)
                    let flags = 0x20 | if shared { 0x1 } else { 0x2 } | if replaces { 0x10 } else { 0x10_0000 };
                    let answer = memory.map(address(at), length(pages), rights, flags, None);
                    if !replaces && model[at..at.saturating_add(pages)].iter().any(Option::is_some) {
                        prop_assert_eq!(answer, Err(Failure::Errno(Errno::Exists)));
                    } else {
                        prop_assert_eq!(answer, Ok(address(at)));
                        model[at..at.saturating_add(pages)].fill(Some(Page { rights: rights.into(), first: 0 }));
                    }
                }
                Operation::Unmap { at, pages } => {
                    prop_assert_eq!(memory.unmap(address(at), length(pages)), Ok(0));
                    model[at..at.saturating_add(pages)].fill(None);
                }
                Operation::Protect { at, pages, rights } => {
                    let answer = memory.protect(address(at), length(pages), rights);
                    // (対応の無いページの手前までは変わる)
                    let covered = model[at..at.saturating_add(pages)].iter().take_while(|page| page.is_some()).count();
                    for page in model[at..at.saturating_add(covered)].iter_mut().flatten() {
                        page.rights = rights;
                    }
                    prop_assert_eq!(answer, if covered == pages { Ok(0) } else { Err(Failure::Errno(Errno::NoMemory)) });
                }
                Operation::Write { at, byte } => {
                    let written = memory.copy_out(address(at), &[byte]).unwrap();
                    let writable = model[at].is_some_and(|page| page.rights & 2 != 0);
                    prop_assert_eq!(written, usize::from(writable));
                    if let Some(page) = &mut model[at] && writable {
                        page.first = byte;
                    }
                }
            }
            for (index, page) in model.iter().enumerate() {
                let mut read = [0xAA];
                let count = memory.copy_in(address(index), &mut read).unwrap();
                // (x86 は、書けるか実行できれば読める)
                // (読めないページは、長さ 0 で出力も変わらない)
                let expected = page.filter(|page| page.rights & 7 != 0).map_or((0, 0xAA), |page| (1, page.first));
                prop_assert_eq!((count, read[0]), expected);
            }
            for pair in memory.layout.areas.as_slice().windows(2) {
                prop_assert!(pair[0].end <= pair[1].start);
            }
        }
    }
}

/// 期待する番地は、Arm の Linux が static PIE を置いた所 (tests/arm64.rs の arm64_dynamic_programs_start_like_linux)。
#[test]
fn a_static_pie_is_placed_by_its_own_length_and_then_aligned() {
    let mut empty = Empty::new(Abi::Arm64);
    let segment = Segment { start: 0, contents: vec![0; 0x1000], zeroes: 0x3_3000, prot: kome::Prot::READ, offset: 0 };
    let main = Image { addressing: Addressing::Relative, align: 0x1_0000, interpreter: None, entry: 0x100, headers: 0x40, header_count: 1, segments: vec![segment], end: 0x3_3010, stack: StackMark::Data, code: sake_linux_core::stat::Span::default(), data: sake_linux_core::stat::Span::default() };
    let (start, _) = empty.memory().place_program(Program { main, interpreter: None }, Sources::default()).unwrap();
    assert_eq!((start.first, start.base, empty.layout.break_start), (0xFFFF_F7FC_0100, 0, 0xAAAA_AAAA_B000));
}

proptest! {
    #[test]
    fn the_stack_limit_at_execution_bounds_new_mappings(soft in prop_oneof![0_u64..1 << 34, Just(UNLIMITED), any::<u64>()], arm64 in any::<bool>()) {
        let abi = if arm64 { Abi::Arm64 } else { Abi::I386 };
        let mut limits = sake_linux_core::limits::Limits::default();
        limits.set(STACK, Limit { soft, hard: UNLIMITED }, false).unwrap();
        let top = abi.mmap_base(limits.stack());
        prop_assert!(top <= abi.task_end().saturating_sub(128 << 20));
        prop_assert_eq!(top == 0, arm64 && soft == UNLIMITED);
        prop_assert!(abi.mmap_base(StackLimit::default()) == abi.task_end().saturating_sub(128 << 20));
    }
}

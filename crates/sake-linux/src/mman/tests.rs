//! メモリの管理の、本物の Linux と比べにくい所の試験 (置ける数の上限)。残りは tests/native.rs が本物と比べる。

use super::{Failure, ProcessMemory, read_executes};
use crate::abi::Abi;
use crate::elf::{Image, StackMark};
use crate::errno::Errno;
use kome::{InstanceId, Kernel, Limits};
use sake_process::space::{PAGE_BYTES, Space};
use sake_guestmem::region::VecRegion;

const PAGE: u64 = PAGE_BYTES;

fn empty(abi: Abi) -> ProcessMemory<VecRegion> {
    let (kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let image = Image { entry: 0, headers: 0, header_count: 0, segments: Vec::new(), end: 0x40_0000, stack: StackMark::Data };
    ProcessMemory::new(abi, Space::new(kernel, abi.width(), VecRegion::default()).unwrap(), image, abi.lowest()).unwrap()
}

/// 自分だけの 0 のページを、決まった番地に置く。
const FIXED: u32 = 0x32;

#[test]
fn the_number_of_areas_is_limited() {
    let mut memory = empty(Abi::I386);
    memory.area_limit = 3;
    let refused = Err(Failure::Errno(Errno::NoMemory));
    let base = 0x5000_0000;
    assert_eq!(memory.map(base, 9 * PAGE, 3, FIXED, None), Ok(base));
    // 途中の権限を変えると三つになり、上限までなら通る。
    assert_eq!(memory.protect(base + 4 * PAGE, PAGE, 1), Ok(0));
    assert_eq!(memory.areas.count(), 3);
    assert_eq!(memory.protect(base + PAGE, PAGE, 1), refused);
    assert_eq!(memory.unmap(base + PAGE, PAGE), refused);
    assert_eq!(memory.areas.count(), 3);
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
#[test]
fn arm64_places_memory_where_linux_does() {
    let mut memory = empty(Abi::Arm64);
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
    assert_eq!(memory.unmap(0x5A00_FFFF_F7FF_4000, 0x4000), Ok(0));
    assert_eq!(memory.map(0, 0x4000, 3, own, None), Ok(0xFFFF_F7FF_4000));
}

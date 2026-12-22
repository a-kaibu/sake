//! メモリの管理の、本物の Linux と比べにくい所の試験 (置ける数の上限)。残りは tests/native.rs が本物と比べる。

use super::{Failure, LOWEST, ProcessMemory, read_executes};
use crate::abi::Abi;
use crate::elf::{Image, StackMark};
use crate::errno::Errno;
use kome::{InstanceId, Kernel, Limits};
use sake_process::space::Space;
use sake_guestmem::region::VecRegion;

const PAGE: u64 = 0x1000;

fn empty(abi: Abi) -> ProcessMemory<VecRegion> {
    let (kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    let image = Image { entry: 0, headers: 0, header_count: 0, segments: Vec::new(), end: 0x40_0000, stack: StackMark::Data };
    ProcessMemory::new(abi, Space::new(kernel, abi.width(), VecRegion::default()).unwrap(), image, LOWEST).unwrap()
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

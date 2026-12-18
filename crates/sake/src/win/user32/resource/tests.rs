use kome::{AddrWidth, BackingOffset, GuestAddr, GuestRange, Kernel, Limits, MapSource, PageSize, Prot};
use sake_guestmem::region::VecRegion;

use sake_cpu::exec::MemFault;

use super::{BLOCK, NonZeroU32, Va, block_entry, wide_bytes};
use crate::mem::Memory;
use crate::host::Control;
use crate::host::fake::{Behavior, FakeHost};
use crate::mem::Backings;

#[test]
fn checked_entries_distinguish_empty_from_truncated() {
    let mut units = vec![0; 16];
    // 先頭は UTF-16 のまま、末尾は空の欄。
    units.splice(..1, [2, 0xd83d, 0xde00]);
    assert_eq!(block_entry(&units, 0, BLOCK), Some([0xd83d, 0xde00].as_slice()));
    assert_eq!(block_entry(&units, 15, BLOCK), Some([].as_slice()));
    assert_eq!(block_entry(&units, 16, BLOCK), None);
    assert_eq!(block_entry(&units[..17], 0, BLOCK), None);
    // A は対象より後ろの欄を読まなかった。
    assert_eq!(block_entry(&units[..3], 0, 1), Some([0xd83d, 0xde00].as_slice()));
    assert_eq!(block_entry(&[0xffff, 0], 0, 1), None);
}

/// LoadStringW と同じく、出力と終端を一つの範囲として書く。
fn write_wide(mem: &mut Memory<'_>, buffer: Va, units: &[u16], room: NonZeroU32) -> Result<u32, MemFault> {
    let (bytes, count) = wide_bytes(units, room);
    mem.write(buffer, &bytes).map(|()| count)
}

#[test]
fn wide_store_checks_the_written_range_before_mutating() {
    let mut host = FakeHost::new(Behavior::default());
    let (mut kernel, _) = Kernel::new(host.begin(), Limits::DEFAULT).unwrap();
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(0x1000).unwrap()).unwrap();
    let mut region = VecRegion::default();
    let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
    let backing = kernel.create_backing(process, 0x2000).unwrap();
    backings.insert(&mut region, backing, 0x2000).unwrap();
    for (addr, offset, prot) in [(0x1000, 0, Prot::READ_WRITE), (0x2000, 0x1000, Prot::READ)] {
        let range = GuestRange::new(GuestAddr::new(addr), 0x1000).unwrap();
        backings.map(&mut kernel, process, range, MapSource::Backing { backing, offset: BackingOffset::new(offset) }, prot).unwrap();
    }
    let dst = Va::new(0x1ffc);
    let text = [0x65e5, 0x672c, 0x8a9e];
    let mut got = [0; 10];
    let mut mem = Memory::new(&kernel, process, &mut backings, &mut region);
    mem.write(Va::new(0x1ffa), &[0xa5; 6]).unwrap();

    // 受け取り先の一部が書けない。最初の 2 単位や手前の番兵は変えない。
    assert!(write_wide(&mut mem, dst, &text, NonZeroU32::new(4).unwrap()).is_err());
    mem.read(Va::new(0x1ffa), &mut got).unwrap();
    assert_eq!(got, [0xa5, 0xa5, 0xa5, 0xa5, 0xa5, 0xa5, 0, 0, 0, 0]);

    // cch 64 の全体は書けなくても、1 単位と終端が入れば成功する。
    assert_eq!(write_wide(&mut mem, dst, &text[..1], NonZeroU32::new(64).unwrap()), Ok(1));
    mem.read(Va::new(0x1ffa), &mut got).unwrap();
    assert_eq!(got, [0xa5, 0xa5, 0xe5, 0x65, 0, 0, 0, 0, 0, 0]);

    // 頁を二つとも書けるなら、またぐ 3 単位を UTF-16LE で写す。
    let page = GuestRange::new(GuestAddr::new(0x2000), 0x1000).unwrap();
    backings.protect(&mut kernel, process, page, Prot::READ_WRITE).unwrap();
    let mut mem = Memory::new(&kernel, process, &mut backings, &mut region);
    assert_eq!(write_wide(&mut mem, dst, &text, NonZeroU32::new(4).unwrap()), Ok(3));
    mem.read(Va::new(0x1ffa), &mut got).unwrap();
    assert_eq!(got, [0xa5, 0xa5, 0xe5, 0x65, 0x2c, 0x67, 0x9e, 0x8a, 0, 0]);
}

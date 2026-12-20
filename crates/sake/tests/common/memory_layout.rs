//! メモリの性質試験 (tests/memory.rs) の配置: 32 ビットのプロセス一つに、二つの実体を別名つきで対応させる。

use kome::{AddrWidth, BackingId, BackingOffset, GuestAddr, GuestRange, InstanceId, Kernel, Limits, MapSource, PageSize, ProcessId, Prot};
use sake::mem::{Backings, Memory};
use sake_guestmem::backing::Backing;
use sake_guestmem::region::Region;

pub const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

/// ゲストの頁 (アドレスを 12 ビットずらした番号) と、そこに見える (実体、実体の中の頁)。
/// 0x10・0x11 は実体 b の頁 0・1、0x20 は b の頁 1 の別名、0x30 は別の実体 c の頁 0。
pub struct Layout {
    pub kernel: Kernel,
    pub process: ProcessId,
    pub backings: Backings,
    pub region: Box<dyn Region>,
    pub pages: [(u32, (BackingId, u64)); 4],
}

/// 既定の上限の kome と、32 ビットのプロセス一つ。
pub fn kernel() -> (Kernel, ProcessId) {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(PAGE).unwrap()).unwrap();
    (kernel, process)
}

pub fn layout(mut region: Box<dyn Region>) -> Layout {
    let (mut kernel, process) = kernel();
    let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
    let b = kernel.create_backing(process, 2 * PAGE).unwrap();
    let c = kernel.create_backing(process, PAGE).unwrap();
    backings.insert(&mut *region, b, 2 * PAGE).unwrap();
    backings.insert(&mut *region, c, PAGE).unwrap();
    for (at, len, backing, offset) in [(0x10000, 2 * PAGE, b, 0), (0x20000, PAGE, b, PAGE), (0x30000, PAGE, c, 0)] {
        let range = GuestRange::new(GuestAddr::new(at), len).unwrap();
        let source = MapSource::Backing { backing, offset: BackingOffset::new(offset) };
        kernel.map(process, range, source, Prot::READ_WRITE).unwrap();
    }
    Layout { kernel, process, backings, region, pages: [(0x10, (b, 0)), (0x11, (b, 1)), (0x20, (b, 1)), (0x30, (c, 0))] }
}

/// 実体の全ての頁 (b の 0・1 と c の 0) を、実行できる別名 0x50・0x51・0x52 から翻訳したコードの頁として守る。
/// 実際の見張りと世代の確かめはブロックの頁 (守ったコードの頁) にしかかからず、守った頁への書き込みは
/// 速い経路の表を通らずに必ず数える。守っていない頁は、遅い経路で一度書いた後は表から書き、数えない。
pub fn protect_all(layout: &mut Layout) {
    let (b, c) = (layout.pages[0].1.0, layout.pages[3].1.0);
    for (at, len, backing) in [(0x50000, 2 * PAGE, b), (0x52000, PAGE, c)] {
        let range = GuestRange::new(GuestAddr::new(at), len).unwrap();
        let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
        layout.kernel.map(layout.process, range, source, Prot::READ_EXECUTE).unwrap();
    }
    let mut memory = Memory::new(&layout.kernel, layout.process, &mut layout.backings, &mut *layout.region);
    for page in [0x50, 0x51, 0x52] {
        assert!(memory.protect_code(sake_guestmem::Page::numbered(page).unwrap()));
    }
}


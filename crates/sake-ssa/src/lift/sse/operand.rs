//! XMM のレーンとメモリのオペランドの読み書き。

use sake_isa::Alignment;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Xmm;
use sake_cpu::inst::{MemRef, Place, Trap};
use sake_cpu::{RegBits, Width};
use sake_num::{Absent, OrAbsent as _};
use crate::lift::Exec;
use crate::ir::{Bin, Chunk, Effect, Span, Value};

impl Exec<'_> {
    /// 二つ目のオペランドの四つの 32 ビットの欄: メモリなら大きさ `span` (`alignment` が `Sixteen` なら番地が 16 の倍数でなければ #GP)。
    ///
    /// # 契約
    /// - 後: 四つの欄 (8 バイトの読み出しの上の二つは 0) を読む作用を足し、その値を返す @test(sse_blocks_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Xmm, Span, Alignment) -> [Value; 4])]
    pub(super) fn whole_operand(&mut self, src: Xmm, span: Span, alignment: Alignment) -> [Value; 4] {
        let source = self.sse_source(src, span, alignment);
        [0, 1, 2, 3].map(|lane| self.source_lane(source, lane))
    }

    /// XMM `xmm` の命令の前の欄 `lane`。
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, u8) -> Value)]
    pub(in crate::lift) fn xmm_load(&mut self, xmm: RegBits, lane: u8) -> Value {
        self.b.yielding(Effect::XmmLoad { xmm, lane })
    }

    /// XMM `xmm` の下の欄から順に `lanes` を書く (残りの欄はそのまま)。
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, &[Value]))]
    pub(super) fn xmm_write(&mut self, xmm: RegBits, lanes: &[Value]) {
        self.xmm_write_from(xmm, 0, lanes);
    }

    /// XMM `xmm` の欄 `first` から順に `lanes` を書く (残りの欄はそのまま。欄 3 の先は書かない)。
    #[flux_rs::spec(fn(&mut Self, xmm: RegBits, u8, &[Value]))]
    pub(in crate::lift) fn xmm_write_from(&mut self, xmm: RegBits, first: u8, lanes: &[Value]) {
        for (lane, value) in (first..4).zip(lanes) {
            self.b.effect(Effect::XmmStore { xmm, lane, value: *value });
        }
    }

    /// 大きさ `span` のメモリのオペランドの 32 ビットの欄。`alignment` が `Sixteen` なら番地が 16 の倍数でなければ #GP。
    pub(super) fn mem_lanes(&mut self, mem: MemRef, span: Span, alignment: Alignment) -> alloc::vec::Vec<Value> {
        let addr = self.address(self.old, mem);
        self.misaligned(addr, alignment);
        let at = self.b.effect(Effect::LoadWide { addr, span });
        (0..span.lanes()).map(|lane| self.b.yielding(Effect::LoadLane { of: at, lane })).collect()
    }

    /// `alignment` が `Sixteen` なら、番地 `addr` が 16 の倍数でなければ #GP の作用を足す。
    pub(super) fn misaligned(&mut self, addr: Value, alignment: Alignment) {
        if alignment == Alignment::Sixteen {
            let low = self.b.bin_c(Bin::And, addr, 15);
            self.b.trap(low, Trap::Protection);
        }
    }

    /// XMM かメモリの、大きさ `span` のオペランドの欄 (レジスタなら全ての欄の値を読み、`span` の欄の数だけ返す)。
    pub(super) fn xmm_lanes(&mut self, src: Xmm, span: Span, alignment: Alignment) -> alloc::vec::Vec<Value> {
        match src {
            Xmm::Reg(reg) => (0..span.lanes()).map(|lane| self.xmm_load(reg, lane)).collect(),
            Xmm::Mem(mem) => self.mem_lanes(mem, span, alignment),
        }
    }

    /// スカラーの演算・変換の二つ目のオペランド (下位と上位の 32 ビット。単精度の上位は 0)。メモリなら大きさの分だけ読む。
    #[flux_rs::spec(fn(&mut Self, Size, Xmm) -> [Value; 2])]
    pub(super) fn scalar_operand(&mut self, size: Size, src: Xmm) -> [Value; 2] {
        match (size, src) {
            (Size::Single, Xmm::Reg(reg)) => [self.xmm_load(reg, 0), self.b.c(0)],
            (Size::Single, Xmm::Mem(mem)) => [self.read(Width::W32, Place::Mem(mem)), self.b.c(0)],
            (Size::Double, Xmm::Reg(reg)) => [self.xmm_load(reg, 0), self.xmm_load(reg, 1)],
            (Size::Double, Xmm::Mem(mem)) => {
                let lanes = self.mem_lanes(mem, Span::Eight, Alignment::Any);
                let zero = self.b.c(0);
                [lanes.first().copied().absent(Absent::Empty, zero), lanes.get(1).copied().absent(Absent::PastEnd, zero)]
            }
        }
    }

    /// XMM かメモリへ書く: レジスタなら `lanes` の欄 (4 つ)、メモリなら `lanes` の欄の数 (2 か 4) の広い書き込み。
    #[flux_rs::spec(fn(&mut Self, Xmm, &[Value], Alignment))]
    pub(super) fn put(&mut self, dst: Xmm, lanes: &[Value], alignment: Alignment) {
        match dst {
            Xmm::Reg(reg) => self.xmm_write(reg, lanes),
            Xmm::Mem(mem) => self.put_mem(mem, lanes, alignment),
        }
    }

    /// メモリへ `lanes` を書く: 一つなら 32 ビットの書き込み、二つか四つなら広い書き込み。`alignment` が `Sixteen` なら番地が
    /// 16 の倍数でなければ #GP。
    #[flux_rs::spec(fn(&mut Self, MemRef, &[Value], Alignment))]
    pub(super) fn put_mem(&mut self, mem: MemRef, lanes: &[Value], alignment: Alignment) {
        let addr = self.address(self.old, mem);
        self.misaligned(addr, alignment);
        self.store = Some(match *lanes {
            [a, b] => Effect::StoreWide { addr, chunk: Chunk::Eight([a, b]) },
            [a, b, c, d] => Effect::StoreWide { addr, chunk: Chunk::Sixteen([a, b, c, d]) },
            [value, ..] => Effect::Store { width: Width::W32, addr, value },
            [] => return,
        });
    }
}

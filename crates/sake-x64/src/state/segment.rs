//! セグメントレジスタへの読み込みを、OS が記述子を調べた後に終える。

use sake_cpu::Flags;
use sake_cpu::segmented::SegReg;

use super::{Cpu, Reg, RegRef, Width};
use crate::inst::Trap;

/// 終えていない、セグメントレジスタへの MOV・POP か、LSS・LFS・LGS。作れるのは参照実行器だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentLoad {
    /// 書くセグメントレジスタ。
    pub(crate) dst: SegReg,
    /// 読んだセレクタ。
    pub(crate) selector: u16,
    /// 次の命令の番地。
    pub(crate) next: u64,
    /// 命令の後の RSP (POP は下ろした分だけ進む)。
    pub(crate) stack: u64,
    /// LSS・LFS・LGS が、読み込みと一緒に書くレジスタと値。
    pub(crate) register: Option<(Reg, Width, u64)>,
}

impl SegmentLoad {
    /// 書くセグメントレジスタ。
    ///
    /// # 契約
    /// - 後: 書くセグメントレジスタ @test(sake-x64::exec contract::a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[must_use]
    pub const fn register(self) -> SegReg {
        self.dst
    }

    /// 読んだセレクタ。
    ///
    /// # 契約
    /// - 後: 読んだセレクタ @test(sake-x64::exec contract::a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[must_use]
    pub const fn selector(self) -> u16 {
        self.selector
    }
}

impl Cpu {
    /// 止まっていたセグメントレジスタへの読み込みを終える。呼ぶ側は、記述子の表がこのセレクタを許すことを確かめておく。
    /// FS・GS の基底は、どの読み込める記述子でも 0。命令の後に起きるトラップがあれば返す。
    ///
    /// # 契約
    /// - 前: `load` はこの状態の今の RIP で止まった命令で、そのセレクタは読み込める @caller
    /// - 拒む: 命令の後のトラップが無ければ `None`
    /// - 後: セレクタを書き、FS・GS なら基底を 0 にし、RIP と RSP を命令の後の値にする。LSS・LFS・LGS ならレジスタにオフセットを書く。TF が立っていれば一命令ごとのトラップ (SS への MOV と POP の直後には起きない) @test(sake-x64::exec contract::a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[flux_rs::spec(fn(&mut Self, SegmentLoad) -> Option<Trap>)]
    pub fn load_segment(&mut self, load: SegmentLoad) -> Option<Trap> {
        self.selectors.set(load.dst, load.selector);
        match load.dst {
            SegReg::Fs => self.fs_base = 0,
            SegReg::Gs => self.gs_base = 0,
            SegReg::Es | SegReg::Cs | SegReg::Ss | SegReg::Ds => {}
        }
        self.rip = load.next;
        self.set_reg(Reg::Rsp, load.stack);
        if let Some((register, width, value)) = load.register {
            self.set_part(width, RegRef::Low(register), value);
        }
        // SS への MOV と POP の直後は一命令ごとのトラップが起きない。LSS は RSP と一緒に読み込むので起きる。
        (self.flags.any(Flags::TF) && (load.dst != SegReg::Ss || load.register.is_some())).then_some(Trap::SingleStep)
    }

    /// FS か GS の基底を OS が番地で与える (arch_prctl と、スレッドを作るときの指定)。セレクタは空になる。
    ///
    /// # 契約
    /// - 後: `sreg` が FS・GS なら基底が `base` でセレクタが 0、他は何も変えない @test(sake-x64::exec contract::a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[flux_rs::spec(fn(&mut Self, SegReg, u64))]
    pub const fn set_segment_base(&mut self, sreg: SegReg, base: u64) {
        match sreg {
            SegReg::Fs => self.fs_base = base,
            SegReg::Gs => self.gs_base = base,
            SegReg::Es | SegReg::Cs | SegReg::Ss | SegReg::Ds => return,
        }
        self.selectors.set(sreg, 0);
    }
}

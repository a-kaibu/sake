//! セグメントレジスタのセレクタ。記述子の表は OS が持つので、セレクタの値と、空かどうかだけを知る。

use crate::inst::{Seg, Trap};
use crate::segmented::SegReg;
use crate::state::{Cpu, Flags};

/// 六つのセグメントレジスタのセレクタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Selectors {
    es: u16,
    cs: u16,
    ss: u16,
    ds: u16,
    fs: u16,
    gs: u16,
}

impl Selectors {
    /// 64 ビットの Windows の上の 32 ビットのスレッドの初めの値 (FS がスレッド環境を指す)。
    pub const WINDOWS: Selectors = Selectors { es: 0x2B, cs: 0x23, ss: 0x2B, ds: 0x2B, fs: 0x53, gs: 0x2B };
    /// 64 ビットの Linux の上の 32 ビットのプロセスの初めの値 (FS と GS は空)。
    pub const LINUX: Selectors = Selectors { es: 0x2B, cs: 0x23, ss: 0x2B, ds: 0x2B, fs: 0, gs: 0 };

    /// 64 ビットの Linux の 64 ビットのプロセスの初めの値 (ES・DS・FS・GS は空)。
    pub const LONG_LINUX: Selectors = Selectors { es: 0, cs: 0x33, ss: 0x2B, ds: 0, fs: 0, gs: 0 };
    /// 64 ビットの Windows の 64 ビットのスレッドの初めの値。
    pub const LONG_WINDOWS: Selectors = Selectors { es: 0x2B, cs: 0x33, ss: 0x2B, ds: 0x2B, fs: 0x53, gs: 0x2B };

    /// `sreg` のセレクタ。
    ///
    /// # 契約
    /// - 後: `sreg` に最後に書いたセレクタ @test(segment_registers_follow_their_encoding)
    #[must_use]
    pub const fn get(self, sreg: SegReg) -> u16 {
        match sreg {
            SegReg::Es => self.es,
            SegReg::Cs => self.cs,
            SegReg::Ss => self.ss,
            SegReg::Ds => self.ds,
            SegReg::Fs => self.fs,
            SegReg::Gs => self.gs,
        }
    }

    /// `sreg` のセレクタを `selector` にする。
    ///
    /// # 契約
    /// - 後: `sreg` のセレクタが `selector` @test(segment_registers_follow_their_encoding)
    #[flux_rs::spec(fn(&mut Self, SegReg, u16) -> ())]
    pub const fn set(&mut self, sreg: SegReg, selector: u16) {
        let slot = match sreg {
            SegReg::Es => &mut self.es,
            SegReg::Cs => &mut self.cs,
            SegReg::Ss => &mut self.ss,
            SegReg::Ds => &mut self.ds,
            SegReg::Fs => &mut self.fs,
            SegReg::Gs => &mut self.gs,
        };
        *slot = selector;
    }

    /// 特権の高い側から IRET で戻ったときの値。CPU は空のセレクタ (1 から 3 も) を 0 にして戻す (Intel SDM の IRET の
    /// RETURN-TO-OUTER-PRIVILEGE-LEVEL)。CS と SS は戻り先として読み直すので変わらない。
    ///
    /// # 契約
    /// - 後: ES・DS・FS・GS の空のセレクタは 0、他は同じ @test(returning_from_the_kernel_clears_empty_selectors)
    #[must_use]
    pub const fn returned(self) -> Selectors {
        Selectors { es: returned(self.es), ds: returned(self.ds), fs: returned(self.fs), gs: returned(self.gs), cs: self.cs, ss: self.ss }
    }

    /// 接頭辞で選べるセグメント (FS・GS) のうち、セレクタが空のもの。
    ///
    /// # 契約
    /// - 後: FS と GS のそれぞれについて、セレクタが空 (0 から 3) か @test(segment_registers_follow_their_encoding)
    #[must_use]
    pub const fn empty(self) -> Empty {
        Empty { fs: is_empty(self.fs), gs: is_empty(self.gs) }
    }
}

/// 空のセレクタか (表の番号が 0。下の 2 ビットの特権は問わない)。
///
/// # 契約
/// - 後: 表の番号と表の種類が 0 なら `true` @test(segment_registers_follow_their_encoding)
#[must_use]
pub const fn is_empty(selector: u16) -> bool {
    selector <= 3
}

/// 64 ビットの Linux の 64 ビットのプロセスが、`sreg` へ `selector` を読み込めるか。読み込めなければ CPU は #GP を起こす。
///
/// 記述子の表 (GDT) で利用者が使えるのは、32 ビットのコード (4)、データ (5)、64 ビットのコード (6)、CPU の番号を限界に持つ
/// 読むだけのデータ (15) で、プロセスごとの表 (LDT) は無い。64 ビットのモードは限界を調べず、FS・GS の基底はどれでも 0。
///
/// # 契約
/// - 後: SS は特権 3 のデータ (0x2B) だけ、他 (CS を除く) は空か利用者の記述子なら `true` @test(long_mode_selectors_follow_the_linux_table) @test(sake-linux::native x86_64_handlers_run_like_linux)
#[must_use]
pub const fn loads_in_long_mode(sreg: SegReg, selector: u16) -> bool {
    match sreg {
        SegReg::Cs => false,
        SegReg::Ss => selector == 0x2B,
        SegReg::Es | SegReg::Ds | SegReg::Fs | SegReg::Gs => is_empty(selector) || (selector & 4 == 0 && matches!(selector >> 3, 4 | 5 | 6 | 15)),
    }
}

/// コードセグメントへ移る仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeReach {
    /// 遠い分岐と呼び出し。記述子の権限は CPU の権限 (3) と同じで、セレクタの RPL は調べない。
    Transfer,
    /// 遠い復帰と IRET。セレクタの RPL も 3。
    Return,
}

/// 遠く移った先のコードセグメントの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeSegment {
    /// 64 ビットのコード。
    Long,
    /// 32 ビットのコード (互換モード)。
    Compatibility,
    /// 移れない (#GP)。
    Refused,
}

/// 遠い分岐、呼び出し、復帰、IRET が調べる記述子の表。表は OS が持つ。
pub trait DescriptorTable {
    /// セレクタ `selector` へ `reach` で移った先のコードセグメント。
    fn code(&self, reach: CodeReach, selector: u16) -> CodeSegment;
    /// IRET が SS へ `selector` を読み込めるか。
    fn stack(&self, selector: u16) -> bool;
}

/// 64 ビットの Linux の記述子の表 (64 ビットのプロセス)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinuxTable;

impl DescriptorTable for LinuxTable {
    /// GDT の 32 ビットのコード (4) と 64 ビットのコード (6) だけが利用者のコード。
    fn code(&self, reach: CodeReach, selector: u16) -> CodeSegment {
        let privileged = match reach {
            CodeReach::Transfer => true,
            CodeReach::Return => selector & 3 == 3,
        };
        match (privileged && selector & 4 == 0, selector >> 3) {
            (true, 6) => CodeSegment::Long,
            (true, 4) => CodeSegment::Compatibility,
            _ => CodeSegment::Refused,
        }
    }

    fn stack(&self, selector: u16) -> bool {
        loads_in_long_mode(SegReg::Ss, selector)
    }
}

/// IRET が書き戻すセレクタ。
///
/// # 契約
/// - 後: 空なら 0、他は `selector` @test(returning_from_the_kernel_clears_empty_selectors)
const fn returned(selector: u16) -> u16 {
    if is_empty(selector) { 0 } else { selector }
}

/// セレクタが空の (触れると #GP になる) セグメント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty {
    /// FS のセレクタが空。
    pub fs: bool,
    /// GS のセレクタが空。
    pub gs: bool,
}

impl Empty {
    /// セグメント `seg` に触れると #GP になるか。
    ///
    /// # 契約
    /// - 後: `seg` のセレクタが空なら `true` (平らなら `false`) @test(segment_registers_follow_their_encoding)
    #[must_use]
    pub const fn hit(self, seg: Seg) -> bool {
        match seg {
            Seg::Flat => false,
            Seg::Fs => self.fs,
            Seg::Gs => self.gs,
        }
    }

    /// 空のセグメントが一つでもあるか。
    ///
    /// # 契約
    /// - 後: FS か GS が空なら `true` @test(segment_registers_follow_their_encoding)
    #[must_use]
    pub const fn any(self) -> bool {
        self.fs || self.gs
    }
}

/// 終えていない、セグメントレジスタへの MOV。作れるのは参照実行器だけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegmentLoad {
    /// 書くセグメントレジスタ。
    pub(crate) dst: SegReg,
    /// 読んだセレクタ。
    pub(crate) selector: u16,
    /// 次の命令の番地。
    pub(crate) next: u32,
}

impl SegmentLoad {
    /// 書くセグメントレジスタ。
    ///
    /// # 契約
    /// - 後: 書くセグメントレジスタ @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[must_use]
    pub const fn register(self) -> SegReg {
        self.dst
    }

    /// 読んだセレクタ。
    ///
    /// # 契約
    /// - 後: 読んだセレクタ @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[must_use]
    pub const fn selector(self) -> u16 {
        self.selector
    }
}

impl Cpu {
    /// 止まっていたセグメントレジスタへの MOV を終える。`base` は OS の記述子の基底で、平らなセグメント (ES・SS・DS) では
    /// 0 でなければならない。命令の後に起きるトラップがあれば返す。
    ///
    /// # 契約
    /// - 前: `load` はこの状態の今の EIP で止まった MOV で、`base` はそのセレクタの記述子の基底 @caller
    /// - 拒む: 命令の後のトラップが無ければ `None`
    /// - 後: セレクタを書き、FS・GS なら基底を `base` にし、EIP を次の命令へ進める。TF が立っていれば一命令ごとのトラップ (SS への MOV の直後には起きない) @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[flux_rs::spec(fn(&mut Self, SegmentLoad, u32) -> Option<Trap>)]
    pub fn load_segment(&mut self, load: SegmentLoad, base: u32) -> Option<Trap> {
        self.set_segment(load.dst, load.selector, base);
        self.regs.eip = load.next;
        (self.regs.flags.any(Flags::TF) && load.dst != SegReg::Ss).then_some(Trap::SingleStep)
    }

    /// セレクタと、FS・GS ならその基底を書く (OS が記述子を替えて読み直させるとき)。
    ///
    /// # 契約
    /// - 後: `sreg` のセレクタが `selector`、FS・GS ならその基底が `base` @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[flux_rs::spec(fn(&mut Self, SegReg, u16, u32) -> ())]
    pub const fn set_segment(&mut self, sreg: SegReg, selector: u16, base: u32) {
        self.selectors.set(sreg, selector);
        match sreg {
            SegReg::Fs => self.regs.fs_base = base,
            SegReg::Gs => self.regs.gs_base = base,
            SegReg::Es | SegReg::Cs | SegReg::Ss | SegReg::Ds => {}
        }
    }
}

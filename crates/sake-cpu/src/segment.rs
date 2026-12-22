//! セグメントレジスタのセレクタ。記述子の表は OS が持つので、セレクタの値と、空かどうかだけを知る。

use crate::inst::{Seg, Trap};
use crate::state::{Cpu, Flags};

/// セグメントレジスタ。並びは命令の番号 (ModRM の reg) の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sreg {
    /// ES。
    Es,
    /// CS。
    Cs,
    /// SS。
    Ss,
    /// DS。
    Ds,
    /// FS。
    Fs,
    /// GS。
    Gs,
}

impl Sreg {
    /// 全てのセグメントレジスタ (番号の順)。
    pub const ALL: [Sreg; 6] = [Sreg::Es, Sreg::Cs, Sreg::Ss, Sreg::Ds, Sreg::Fs, Sreg::Gs];

    /// ModRM の reg の番号のセグメントレジスタ。
    ///
    /// # 契約
    /// - 拒む: 6 以上なら `None` (定義されていない番号)
    /// - 後: 番号 `bits` のセグメントレジスタ @test(segment_registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: 番号はどの値でも (6 以上は拒む)
    #[must_use]
    #[flux_rs::spec(fn(u8) -> Option<Sreg>)]
    pub const fn from_bits(bits: u8) -> Option<Sreg> {
        Some(match bits {
            0 => Sreg::Es,
            1 => Sreg::Cs,
            2 => Sreg::Ss,
            3 => Sreg::Ds,
            4 => Sreg::Fs,
            5 => Sreg::Gs,
            _ => return None,
        })
    }
}

/// 六つのセグメントレジスタのセレクタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    /// `sreg` のセレクタ。
    ///
    /// # 契約
    /// - 後: `sreg` に最後に書いたセレクタ @test(segment_registers_follow_their_encoding)
    ///
    /// 篩型で絞らない: セレクタはどの 16 ビットの値もありうる
    #[must_use]
    #[flux_rs::spec(fn(Self, Sreg) -> u16)]
    pub const fn get(self, sreg: Sreg) -> u16 {
        match sreg {
            Sreg::Es => self.es,
            Sreg::Cs => self.cs,
            Sreg::Ss => self.ss,
            Sreg::Ds => self.ds,
            Sreg::Fs => self.fs,
            Sreg::Gs => self.gs,
        }
    }

    /// `sreg` のセレクタを `selector` にする。
    ///
    /// # 契約
    /// - 後: `sreg` のセレクタが `selector` @test(segment_registers_follow_their_encoding)
    /// - 変える: self
    ///
    /// 篩型で絞らない: セレクタはどの 16 ビットの値もありうる
    #[flux_rs::spec(fn(&mut Self, Sreg, u16) -> ())]
    pub const fn set(&mut self, sreg: Sreg, selector: u16) {
        let slot = match sreg {
            Sreg::Es => &mut self.es,
            Sreg::Cs => &mut self.cs,
            Sreg::Ss => &mut self.ss,
            Sreg::Ds => &mut self.ds,
            Sreg::Fs => &mut self.fs,
            Sreg::Gs => &mut self.gs,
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
///
/// 篩型で絞らない: セレクタはどの 16 ビットの値もありうる
#[must_use]
#[flux_rs::spec(fn(u16) -> bool)]
pub const fn is_empty(selector: u16) -> bool {
    selector <= 3
}

/// IRET が書き戻すセレクタ。
///
/// # 契約
/// - 後: 空なら 0、他は `selector` @test(returning_from_the_kernel_clears_empty_selectors)
///
/// 篩型で絞らない: セレクタはどの 16 ビットの値もありうる
#[flux_rs::spec(fn(u16) -> u16)]
const fn returned(selector: u16) -> u16 {
    if is_empty(selector) { 0 } else { selector }
}

/// セレクタが空の (触れると #GP になる) セグメント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty {
    fs: bool,
    gs: bool,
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
    pub(crate) dst: Sreg,
    /// 読んだセレクタ。
    pub(crate) selector: u16,
    /// 命令のバイト数。
    pub(crate) len: u8,
}

impl SegmentLoad {
    /// 書くセグメントレジスタ。
    ///
    /// # 契約
    /// - 後: 書くセグメントレジスタ @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    #[must_use]
    pub const fn register(self) -> Sreg {
        self.dst
    }

    /// 読んだセレクタ。
    ///
    /// # 契約
    /// - 後: 読んだセレクタ @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    ///
    /// 篩型で絞らない: セレクタはどの 16 ビットの値もありうる
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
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
    /// - 変える: self.regs, self.selectors
    ///
    /// 篩型で絞らない: 基底は全ての 32 ビットの値がありうる
    #[flux_rs::spec(fn(&mut Self, SegmentLoad, u32) -> Option<Trap>)]
    pub fn load_segment(&mut self, load: SegmentLoad, base: u32) -> Option<Trap> {
        self.set_segment(load.dst, load.selector, base);
        self.regs.eip = self.regs.eip.wrapping_add(u32::from(load.len));
        (self.regs.flags.any(Flags::TF) && load.dst != Sreg::Ss).then_some(Trap::SingleStep)
    }

    /// セレクタと、FS・GS ならその基底を書く (OS が記述子を替えて読み直させるとき)。
    ///
    /// # 契約
    /// - 後: `sreg` のセレクタが `selector`、FS・GS ならその基底が `base` @test(a_segment_load_stops_before_the_instruction_and_is_finished_outside)
    /// - 変える: self.regs, self.selectors
    ///
    /// 篩型で絞らない: セレクタと基底はどの値もありうる
    #[flux_rs::spec(fn(&mut Self, Sreg, u16, u32) -> ())]
    pub const fn set_segment(&mut self, sreg: Sreg, selector: u16, base: u32) {
        self.selectors.set(sreg, selector);
        match sreg {
            Sreg::Fs => self.regs.fs_base = base,
            Sreg::Gs => self.regs.gs_base = base,
            Sreg::Es | Sreg::Cs | Sreg::Ss | Sreg::Ds => {}
        }
    }
}

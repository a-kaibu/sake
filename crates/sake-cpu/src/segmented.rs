//! セグメントのある x86: 16 ビットのコード (PC-98 の MS-DOS、16 ビットの Windows) の意味定義と参照実行器。
//!
//! 演算の意味 ([`crate::alu`]) と、セグメントに依らない命令 ([`crate::inst::Op`]) は、平らな 32 ビットの実行器
//! ([`crate::exec`]) と同じものを使う。ここが足すのは、番地にセグメントの基底・上限・権利を通すことと、スタック・
//! 分岐・セグメントのレジスタ・入出力のように、幅やセグメントで形の変わる命令だけである。
//!
//! | モジュール | 中身 |
//! | --- | --- |
//! | [`inst`] | セグメントのある命令の意味定義 |
//! | [`crate::decode::segmented`] | バイト列から命令への解読 (既定の幅は CS が決める) |
//! | [`exec`] | 参照実行器 |
//!
//! セレクターが指すもの (実モードなら値 × 16、16 ビットの Windows なら記述子の表) と、入出力の口の向こうは、
//! [`World`] として外から渡す。

use sake_save::Save;
use crate::exec::Bus;
use crate::state::{Cpu, Width};

pub mod exec;
pub mod inst;

/// セグメントのレジスタ。命令の中の 3 ビットの番号の順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegReg {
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

impl SegReg {
    /// 全てのセグメントのレジスタ。番号の順。
    pub const ALL: [SegReg; 6] = [SegReg::Es, SegReg::Cs, SegReg::Ss, SegReg::Ds, SegReg::Fs, SegReg::Gs];

    /// 命令の中の番号の下位 3 ビットから決める。
    ///
    /// # 契約
    /// - 拒む: 番号の下位 3 ビットが 6・7 (レジスタが無い) なら `None`
    /// - 後: 番号のレジスタ (0 ES、1 CS、2 SS、3 DS、4 FS、5 GS) @test(segment_numbers_follow_the_encoding)
    #[must_use]
    pub const fn from_bits(bits: u8) -> Option<SegReg> {
        match bits % 8 {
            0 => Some(SegReg::Es),
            1 => Some(SegReg::Cs),
            2 => Some(SegReg::Ss),
            3 => Some(SegReg::Ds),
            4 => Some(SegReg::Fs),
            5 => Some(SegReg::Gs),
            _ => None,
        }
    }
}

/// セグメントのある CPU の状態。EIP は CS の中の位置 (線形番地ではない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SegCpu {
    /// 平らな実行器と共通の状態 (整数のレジスタ、x87、SSE)。FS・GS の基底とセレクターの欄は使わない。
    #[save(1)]
    pub cpu: Cpu,
    /// セグメントのレジスタ。
    #[save(2)]
    pub segments: Segments,
    /// 直前の命令が SS を書いたか、STI で割り込みを許した。次の一命令が終わるまで、外からの割り込みを届けない
    /// (SS と SP を続けて変える間に割り込みが入ると、スタックが壊れるため)。
    #[save(3)]
    pub holds_interrupts: bool,
}

impl SegCpu {
    /// 実モードで `selector:ip` から始まる状態 (他のセグメントもセレクター `selector`)。
    ///
    /// # 契約
    /// - 後: 整数のレジスタが 0、EIP が `ip`、六つのセグメントが実モードの `selector` @test(real_segments_are_sixteen_times_the_selector)
    #[must_use]
    pub fn real(Start { selector, ip }: Start) -> SegCpu {
        SegCpu { cpu: Cpu::new(crate::u16_to_u32(ip)), segments: Segments::all(Segment::real(selector)), holds_interrupts: false }
    }
}

/// CPU の動く形。特権の要る命令の扱いと、x87 の環境の並びを決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 実モード。入出力・CLI・HLT などを全て許す。
    Real,
    /// 保護モードの利用者のコード (特権の段 3、IOPL 0)。特権の要る命令は #GP になる。
    User,
}

/// CPU の外: 線形番地のメモリ ([`Bus`])、セレクターの指すもの、入出力の口。
pub trait World: Bus {
    /// CPU の動く形。
    fn mode(&self) -> Mode;

    /// セレクターをセグメントのレジスタへ読み込んだときの中身。`now` は今の中身 (実モードは基底だけを変える)。
    #[flux_rs::spec(fn(&mut Self, SegReg, u16, Segment) -> Result<Segment, Exception>)]
    fn select(&mut self, reg: SegReg, selector: u16, now: Segment) -> Result<Segment, Exception>;

    /// 口 `port` から幅 `width` の値を読む。[`Mode::Real`] のときだけ呼ばれる。
    #[flux_rs::spec(fn(&mut Self, u16, Width) -> u32)]
    fn input(&mut self, port: u16, width: Width) -> u32;

    /// 口 `port` へ幅 `width` の値を書く。[`Mode::Real`] のときだけ呼ばれる。
    #[flux_rs::spec(fn(&mut Self, u16, Width, u32))]
    fn output(&mut self, port: u16, width: Width, value: u32);
}

#[cfg(test)]
mod tests;

mod descriptor;
pub use self::descriptor::{Rights, Touch, Segment, Segments, Reach, Start, select_real};
mod exception;
pub use self::exception::{Exception};

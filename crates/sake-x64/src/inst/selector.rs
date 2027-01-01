//! セグメントレジスタのセレクタを読み書きする命令。

use sake_cpu::segmented::SegReg;

use super::{MemRef, Place};
use crate::state::{Reg, Width};

/// セレクタの読み書き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectorMove {
    /// MOV r/m, SegReg: セレクタ `src` を書く。宛先がレジスタなら幅 `width` へ 0 で広げ、メモリなら 16 ビットだけ書く。
    Store {
        /// 書くレジスタの幅 (メモリなら常に 16 ビット)。
        width: Width,
        /// 書く場所。
        dst: Place,
        /// 読むセグメントレジスタ。
        src: SegReg,
    },
    /// MOV SegReg, r/m16: 16 ビットのセレクタを読む。記述子の表は OS が持つので、参照実行器は命令の前の状態のまま
    /// [`crate::exec::Exit::LoadSegment`] で止まり、実行の統括が [`crate::Cpu::load_segment`] で終える。
    Load {
        /// 書くセグメントレジスタ (CS は書けない)。
        dst: SegReg,
        /// 読む場所。
        src: Place,
    },
    /// LSS・LFS・LGS: 幅 `width` のオフセットと、続く 16 ビットのセレクタを読む。セグメントは [`Self::Load`] と同じに止まって
    /// 終え、終えるときにオフセットを `register` へ書く。
    LoadFar {
        /// 書くセグメントレジスタ (SS・FS・GS)。
        dst: SegReg,
        /// オフセットを書くレジスタ。
        register: Reg,
        /// オフセットの幅。
        width: Width,
        /// 遠いポインタの番地。
        src: MemRef,
    },
}

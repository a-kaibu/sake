//! 要素を動かす命令。

use super::{Lane, Permute, Shape};
use crate::state::{Gpr, Size, Vreg};

/// 要素を動かす命令と、即値の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// `within` ビットの塊ごとに、要素の並びを逆にする (REV16・REV32・REV64)。
    Reverse {
        /// 塊の幅。
        within: Lane,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 要素の並べ替え。
    Permute {
        /// 並べ方。
        op: Permute,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
    /// 二つをつないだバイトの並びから取り出す (EXT)。
    Extract {
        /// 始めのバイトの番号。
        from: u32,
        /// 結果の形 (要素はバイト)。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 下。
        rn: Vreg,
        /// 上。
        rm: Vreg,
    },
    /// 表を引く (TBL・TBX)。
    Table {
        /// 表のレジスタの数 (1 から 4)。
        registers: u32,
        /// 表の外の番号で、元の値を残すか (でなければ 0)。
        keep: bool,
        /// 結果の形 (要素はバイト)。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 表の最初のレジスタ。
        rn: Vreg,
        /// 番号。
        rm: Vreg,
    },
    /// 一つの要素を全ての位置に写す (DUP。一つだけの形は MOV)。
    Duplicate {
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
        /// 元の要素の番号。
        index: u32,
    },
    /// 汎用レジスタを全ての位置に写す (DUP。一つだけの形は FMOV)。
    FromGpr {
        /// 結果の形。
        shape: Shape,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Gpr,
    },
    /// 汎用レジスタを一つの要素に書き、他の要素は残す (INS)。
    InsertGpr {
        /// 要素の幅。
        lane: Lane,
        /// 書く要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Gpr,
    },
    /// 一つの要素を一つの要素に書き、他の要素は残す (INS)。
    InsertLane {
        /// 要素の幅。
        lane: Lane,
        /// 書く要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Vreg,
        /// 元。
        rn: Vreg,
        /// 元の要素の番号。
        from: u32,
    },
    /// 一つの要素を汎用レジスタに書く (UMOV・SMOV・FMOV)。
    ToGpr {
        /// 符号で広げる幅。無ければ 0 で広げる。
        sign: Option<Size>,
        /// 要素の幅。
        lane: Lane,
        /// 元の要素の番号。
        index: u32,
        /// 書き込み先。
        rd: Gpr,
        /// 元。
        rn: Vreg,
    },
    /// 即値を書く (MOVI・MVNI・FMOV)。
    Immediate {
        /// レジスタ全体の値。
        value: u128,
        /// 書き込み先。
        rd: Vreg,
    },
    /// 即値とのビットごとの演算 (ORR・BIC)。
    LogicImmediate {
        /// 1 のビットを落とすか (でなければ立てる)。
        clear: bool,
        /// レジスタ全体の値。
        value: u128,
        /// 結果の形。
        shape: Shape,
        /// 書き込み先で、元の値。
        rd: Vreg,
    },
}

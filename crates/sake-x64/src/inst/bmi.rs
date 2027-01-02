//! BMI1・BMI2・LZCNT と POPCNT。

use crate::state::Reg;

/// 汎用レジスタのビットを数える・取り出す・並べ替える命令の種類。読むもう一つのレジスタは、種類が持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bmi {
    /// POPCNT。
    Popcnt,
    /// TZCNT。
    Tzcnt,
    /// LZCNT。
    Lzcnt,
    /// ANDN。
    Andn {
        /// 反転するレジスタ。
        first: Reg,
    },
    /// BLSR。
    Blsr,
    /// BLSMSK。
    Blsmsk,
    /// BLSI。
    Blsi,
    /// BZHI。
    Bzhi {
        /// 番号を持つレジスタ。
        index: Reg,
    },
    /// BEXTR。
    Bextr {
        /// 始めと長さを持つレジスタ。
        control: Reg,
    },
    /// PDEP。読む値は `src`、位置は `mask`。
    Pdep {
        /// 置くビットを持つレジスタ。
        value: Reg,
    },
    /// PEXT。
    Pext {
        /// 取り出すビットを持つレジスタ。
        value: Reg,
    },
    /// MULX: RDX (EDX) と `src` の符号なしの積の上を `dst`、下を `low` に書く。
    Mulx {
        /// 積の下を書くレジスタ。
        low: Reg,
    },
    /// SHLX。
    Shlx {
        /// シフトの回数を持つレジスタ。
        count: Reg,
    },
    /// SARX。
    Sarx {
        /// シフトの回数を持つレジスタ。
        count: Reg,
    },
    /// SHRX。
    Shrx {
        /// シフトの回数を持つレジスタ。
        count: Reg,
    },
    /// RORX。
    Rorx {
        /// 右に回す数 (幅で割った余りを使う)。
        count: u8,
    },
    /// CRC32 (SSE4.2): `dst` の下の 32 ビットを初めの値にして、`src` の CRC-32C を `dst` に書く (上は 0)。
    Crc32,
}

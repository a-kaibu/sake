//! SSE4.2 の文字列の比較の命令の形。

use sake_cpu::sse::strings::Control;

use super::Xmm;
use crate::state::{Width, XmmReg};

/// 文字列の長さの決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lengths {
    /// 0 の欄まで (PCMPISTRM・PCMPISTRI)。
    Terminated,
    /// 一つ目は RAX、二つ目は RDX の値 (PCMPESTRM・PCMPESTRI)。REX.W が無ければ下の 32 ビット。
    Registers(Width),
}

/// 答えの書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringOutput {
    /// 番号を ECX に書く (PCMPESTRI・PCMPISTRI)。
    Index,
    /// 覆いを XMM0 に書く (PCMPESTRM・PCMPISTRM)。
    Mask,
}

/// PCMPESTRM・PCMPESTRI・PCMPISTRM・PCMPISTRI。メモリのオペランドは揃っていなくてよい。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StringCompare {
    /// 即値。
    pub control: Control,
    /// 長さの決め方。
    pub lengths: Lengths,
    /// 答えの書き方。
    pub output: StringOutput,
    /// 一つ目 (ModRM の reg)。
    pub a: XmmReg,
    /// 二つ目 (ModRM の r/m)。
    pub b: Xmm,
}

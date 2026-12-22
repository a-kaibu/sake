//! MMX の作用の部品: 一つの MMX の命令 ([`MmxStep`])。
//!
//! MM レジスタは x87 の物理的なレジスタの仮数で、命令は TOP と空きの印も変える。命令は丸ごと一つの作用で、待っている隠して
//! いない例外の確かめ、メモリの相手の読み書き、計算、x87 の状態の変更の全てをこの作用が行う (参照実行器の MMX の命令と
//! 同じ意味)。x87 の状態の変更は命令の終わりで決まり、メモリへ書けなかったときだけ、書けなかった命令も TOP を 0 にする。

use sake_cpu::inst::Place;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::sse::Way;
use sake_cpu::{Reg, RegRef};

use super::Value;

/// 持ち上げる MMX の命令 ([`crate::lift::mmx_lifted`] が真の命令だけ)。作るのは [`LiftedMmx::new`] だけなので、
/// MMX の作用を受け取る側 (最適化の段) は持ち上げない命令を確かめなくてよい。
///
/// ```compile_fail
/// // 持ち上げない命令 (MOVQ2DQ) を、確かめずに包むことはできない。
/// let _ = sake_ssa::ir::LiftedMmx(sake_cpu::inst::mmx::Mmx::ToXmm { xmm: 0, mm: 0 });
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiftedMmx(Mmx);

impl LiftedMmx {
    /// 持ち上げる命令 `op` を包む。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 (`lift::mmx_lifted` が偽) なら `None`
    /// - 後: `op` を包んだもの @test(support_matches_what_the_lifter_does)
    #[must_use]
    pub const fn new(op: Mmx) -> Option<LiftedMmx> {
        if crate::lift::mmx_lifted(op) { Some(LiftedMmx(op)) } else { None }
    }

    /// 包んだ命令。
    ///
    /// # 契約
    /// - 後: new に渡した命令 @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn get(self) -> Mmx {
        self.0
    }

    /// 読む汎用レジスタ (MOVD mm, r32 と PINSRW のレジスタの形)。
    ///
    /// # 契約
    /// - 拒む: 汎用レジスタを読まない命令なら `None`
    /// - 後: 読むレジスタ @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn source(self) -> Option<Reg> {
        match self.0 {
            Mmx::MoveToMm { src: Place::Reg(at), .. } | Mmx::InsertWord { src: Place::Reg(at), .. } => Some(at.reg),
            Mmx::MoveToMm { src: Place::Mem(_), .. }
            | Mmx::InsertWord { src: Place::Mem(_), .. }
            | Mmx::MoveFromMm { .. }
            | Mmx::Move { .. }
            | Mmx::Int { .. }
            | Mmx::Bits { .. }
            | Mmx::Mix { .. }
            | Mmx::Shift { .. }
            | Mmx::Shuffle { .. }
            | Mmx::MoveMask { .. }
            | Mmx::ExtractWord { .. }
            | Mmx::MaskedStore { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::FromInts { .. }
            | Mmx::ToInts { .. }
            | Mmx::Empty => None,
        }
    }

    /// 書く汎用レジスタ (MOVD r32, mm・PMOVMSKB・PEXTRW)。
    ///
    /// # 契約
    /// - 拒む: 汎用レジスタへ書かない命令なら `None`
    /// - 後: 書くレジスタ @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn target(self) -> Option<RegRef> {
        match self.0 {
            Mmx::MoveFromMm { dst: Place::Reg(at), .. } | Mmx::MoveMask { dst: at, .. } | Mmx::ExtractWord { dst: at, .. } => Some(at),
            Mmx::MoveFromMm { dst: Place::Mem(_), .. }
            | Mmx::MoveToMm { .. }
            | Mmx::InsertWord { .. }
            | Mmx::Move { .. }
            | Mmx::Int { .. }
            | Mmx::Bits { .. }
            | Mmx::Mix { .. }
            | Mmx::Shift { .. }
            | Mmx::Shuffle { .. }
            | Mmx::MaskedStore { .. }
            | Mmx::ToXmm { .. }
            | Mmx::FromXmm { .. }
            | Mmx::FromInts { .. }
            | Mmx::ToInts { .. }
            | Mmx::Empty => None,
        }
    }
}

/// 一つの MMX の命令 (参照実行器の MMX の命令と同じ意味)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MmxStep {
    /// 命令 (メモリの相手の番地の式は使わない: 読み書きする番地は `addr`、読む汎用レジスタの値は `value`)。
    pub op: LiftedMmx,
    /// 命令の番地。
    pub at: u32,
    /// 命令のバイト数。
    pub len: u8,
    /// メモリの相手の番地 (セグメントの基底を足した後。メモリの相手が無ければ使わない)。
    pub addr: Value,
    /// 読む汎用レジスタの値 (読まない命令は使わない)。
    pub value: Value,
}

impl MmxStep {
    /// メモリの相手の向きとバイト数。
    ///
    /// # 契約
    /// - 拒む: メモリの相手が無ければ `None`
    /// - 後: 向き (読むか書くか) とバイト数 (2・4・8) @test(mmx_blocks_match_the_reference)
    ///
    /// 篩型で絞らない: バイト数は形ごとの定数
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<(Way, u32)>)]
    pub const fn memory(self) -> Option<(Way, u32)> {
        match self.op.0.memory() {
            Some((_, way, bytes)) => Some((way, bytes)),
            None => None,
        }
    }

    /// メモリへ書く命令か (この作用が `addr` へ書く。命令の最後の作用)。
    ///
    /// # 契約
    /// - 後: MOVD m32, mm・MOVQ m64, mm・MOVNTQ なら真 @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self.memory(), Some((Way::Store, _)))
    }

    /// 作用の値 (`Node::Load(作用の番号)`) を返すか (汎用レジスタへ書く命令)。
    ///
    /// # 契約
    /// - 後: MOVD r32, mm・PMOVMSKB・PEXTRW なら真 @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn yields(self) -> bool {
        self.op.target().is_some()
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: addr・value を `map` で置き換えた作用 @test(simplify_and_dedupe_are_equivalent_on_mmx_blocks)
    #[must_use]
    pub fn map(self, map: impl Fn(Value) -> Value) -> MmxStep {
        MmxStep { addr: map(self.addr), value: map(self.value), ..self }
    }
}

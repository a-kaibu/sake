//! 最適化の段のコンパイラ。x86 の命令バイトから一つの基本ブロックを作る。実行、置き場、
//! 頁の世代、baseline への切り替えは [`crate::dispatch`] の仕事。ここでは何も実行しない。
//!
//! ```
//! use sake_wasm::compiler::Compiler;
//!
//! let compiler = Compiler::default();
//! let compiled = compiler.compile(0x1000, &[0x01, 0xC8, 0xC3], None).unwrap(); // add eax,ecx; ret
//! assert_eq!((compiled.block.insts, compiled.block.bytes), (2, 3));
//! assert!(compiled.block.wasm.starts_with(b"\0asm"));
//! ```

use sake_cpu::f80::Precision;
use sake_cpu::ieee::Size;
use sake_meter::{Frame, Meter, Off, Phase};
use sake_num::{Absent, OrAbsent as _};
use sake_ssa::lift::lift_bytes;

use crate::head::{Head, Imports};
use crate::tier::{self, Prepared};
use crate::translate::Block;

pub use sake_cpu::exec::{BlockLimit, Gate};
pub use sake_ssa::ir::Stop;

/// 翻訳時にだけ選ぶ最適化。通常は両方行い、比較試験で一つずつ外せる。
/// 命令の解読・持ち上げ・状態の復元・妥当性の検査は常に行う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passes {
    /// 定数畳み込み・共通部分式などの簡約 (重複ロードを除いた後の再簡約も含む)。
    pub simplify: bool,
    /// 同じ番地の重複ロードを除く (書き込んだ値の転送を含む)。
    pub dedupe_loads: bool,
}

impl Default for Passes {
    fn default() -> Self {
        Self { simplify: true, dedupe_loads: true }
    }
}

/// 最適化の段が x87 の値を持つ形。形ごとに、`env.float` を呼ばずに計算できる精度が違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// f64 の局所変数で、53 ビットの精度のときだけ計算する。
    Double,
    /// f64 の局所変数で、24 ビットの精度のときだけ計算する (結果を単精度へ丸める)。
    Single,
    /// 80 ビットの値のまま持ち、どの精度の計算も `env.float` ([`crate::float`]) に任せる。
    Extended,
}

impl Shape {
    /// 精度 `precision` の計算に使う形。
    ///
    /// # 契約
    /// - 後: 53 ビットなら Double、24 ビットなら Single、64 ビットなら Extended @test(a_block_leaving_for_its_precision_is_rebuilt_for_it)
    #[must_use]
    pub const fn of(precision: Precision) -> Shape {
        match precision {
            Precision::Single => Shape::Single,
            Precision::Double => Shape::Double,
            Precision::Extended => Shape::Extended,
        }
    }
}

/// 翻訳の履歴やゲストの状態を持たない。最適化の選択と module の頭は生成時に固定する。
#[derive(Debug)]
pub struct Compiler {
    head: Head,
    pub(crate) passes: Passes,
    /// 一つのブロックの命令の数の上限 (実行の統括は翻訳の形の `block_limit` を渡す)。
    pub(crate) limit: BlockLimit,
    /// 出口を詰めた命令列を生成するか。実行器には渡さない。
    compact_exits: bool,
    /// x87 の値を f64 で持つとき ([`Shape::Extended`] でないとき) に計算する精度。
    native: Size,
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new(Passes::default())
    }
}

/// 入力のうち翻訳した範囲と、最適化後の Guest SSA の計数。
#[derive(Debug, PartialEq, Eq)]
pub struct Compiled {
    /// 実行時と同じ ABI の module。入力の先頭から `block.bytes` バイトだけ翻訳した。
    pub block: Block,
    /// このブロックの終わり方。入力がちょうど尽きた場合も次の命令を読めないので Undecodable。
    pub stop: Stop,
    /// 簡約と重複の除去の後の値の数。
    pub nodes: usize,
    /// 残った作用の数。
    pub effects: usize,
    /// 重複ロードを除き、もう一度簡約したか。
    pub deduped: bool,
}

impl Compiled {
    /// `prepared` から作った module `block` と、その計数。
    const fn of(block: Block, prepared: &Prepared) -> Compiled {
        let ir = &prepared.block;
        Compiled { block, stop: ir.stop, nodes: ir.nodes.len(), effects: ir.effects.len(), deduped: prepared.deduped }
    }
}

/// 最適化の段がブロックを返さなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// 最初の命令を解読できない (Undecodable) か、解読したが持ち上げられない (Unlifted)。
    Empty(Stop),
    /// 持ち上げたが module を作れない。
    Unemitted,
}

impl Compiler {
    /// # 契約
    /// - 後: 選んだ最適化を翻訳時にだけ用いる。実行時の切り替えは生成しない。ブロックの上限は [`BlockLimit::MAX`] @test(the_default_compiler_enables_both_optional_passes)
    #[must_use]
    pub fn new(passes: Passes) -> Self {
        Self { head: Head::new(Imports::Memory), passes, limit: BlockLimit::MAX, compact_exits: true, native: Size::Double }
    }

    /// x87 の値を `shape` の形で持つ翻訳器 (他は [`Compiler::default`] と同じ)。
    ///
    /// # 契約
    /// - 後: Double は default と同じ。Single は 24 ビットの精度で計算するブロックを、Extended は計算を `env.float` ([`crate::float`]) に任せて制御語の精度で抜けないブロックを作る。x87 の無いブロックの命令はどれも同じ @test(extended_blocks_run_the_same_as_the_reference) @test(single_precision_blocks_stay_in_the_module_without_calls)
    #[must_use]
    pub fn shaped(shape: Shape) -> Self {
        match shape {
            Shape::Double => Self::default(),
            Shape::Single => Self { native: Size::Single, ..Self::default() },
            Shape::Extended => Self { head: Head::new(Imports::Float), ..Self::default() },
        }
    }

    /// 一つのブロックに入れる命令の数の上限を選ぶ。
    ///
    /// # 契約
    /// - 後: 以後の翻訳は命令を `limit` 個入れたところでブロックを終える (Stop::Limit) @test(every_block_limit_holds_in_every_tier) @test(the_compiler_respects_gate_limit_and_wrapping_addresses)
    #[must_use]
    pub const fn with_limit(mut self, limit: BlockLimit) -> Self {
        self.limit = limit;
        self
    }

    /// 出口の状態を書き出す命令列を詰めるかを選ぶ。既定は真。偽は従来の命令列との比較用。
    ///
    /// # 契約
    /// - 後: 出口の生成だけに `enabled` を使う。生成した Wasm は設定を読まず、出口の状態・返り値も同じ @test(compact_exits_are_enabled_by_default_and_change_only_the_emission) @test(compiled_exit_eip_and_steps_match_each_exit_kind)
    #[must_use]
    pub const fn with_compact_exits(mut self, enabled: bool) -> Self {
        self.compact_exits = enabled;
        self
    }

    /// `start` に置いた `bytes` から一つの基本ブロックを翻訳する。実行器の読み出しの代わりに
    /// バイト列を解読し、同じ持ち上げ・簡約・重複ロードの除去・Wasm 生成を行う。
    ///
    /// # 契約
    /// - 拒む: 先頭で止まれば Empty、持ち上げたが module を作れなければ Unemitted
    /// - 後: 最大 `limit` ([`Compiler::with_limit`]) 命令。先頭以外の gate、読めない命令、持ち上げられない命令の手前か、分岐の直後までの module と計数 @test(the_compiler_reports_why_it_has_no_block) @test(the_compiler_respects_gate_limit_and_wrapping_addresses) @test(the_compiler_and_both_runtime_paths_emit_the_same_block)
    pub fn compile(&self, start: u32, bytes: &[u8], gate: Option<Gate>) -> Result<Compiled, Error> {
        let lifted = lift_bytes(start, bytes, gate, self.limit);
        let prepared = tier::optimize(lifted, self.passes, &mut Off);
        let block = self.emit(core::slice::from_ref(&prepared.block), None, None, self.native, &mut Off)?;
        Ok(Compiled::of(block, &prepared))
    }

    /// 最適化の段の module (x87 の値を f64 で持つ頭なら、精度 `native` で計算する) とその範囲・命令の数・XMM/MXCSR を使うか。生成だけを Emit の枠に入れる。
    #[flux_rs::spec(fn<R>(&Self, &[sake_ssa::ir::Block], Option<&crate::region::Continuation>, Option<&crate::region::Inlined>, Size, &mut R) -> Result<Block, Error>)]
    pub(crate) fn emit<R: Meter + ?Sized>(&self, blocks: &[sake_ssa::ir::Block], continuation: Option<&crate::region::Continuation>, inlined: Option<&crate::region::Inlined>, native: Size, meter: &mut R) -> Result<Block, Error> {
        if let Some(stop) = blocks.first().and_then(nothing) {
            return Err(Error::Empty(stop));
        }
        let open = meter.enter(Frame::Phase(Phase::Emit));
        let wasm = tier::module_of(&self.head, blocks, continuation, inlined, self.compact_exits, native);
        meter.leave(open);
        wasm.and_then(|wasm| whole(blocks, inlined, wasm)).ok_or(Error::Unemitted)
    }
}

/// 命令が一つも無ければ、その理由。
///
/// # 契約
/// - 拒む: 命令があれば `None`
/// - 後: 持ち上げが止まった理由 @test(the_compiler_reports_why_it_has_no_block)
fn nothing(block: &sake_ssa::ir::Block) -> Option<Stop> {
    block.steps.is_empty().then_some(block.stop)
}

/// 持ち上げたブロック `blocks` (最初が入口) から作った module `wasm` と、その範囲。
///
/// # 契約
/// - 前: 呼び出し先の写しの他は、入口の先頭が一番低い @caller
/// - 拒む: `blocks` が空なら `None`
/// - 後: 入口から一番遠い終わりまでの範囲 (呼び出し先の写しは `inlined` の印で分けて、写しごとの範囲)・命令の数の和・使う状態の合併と、入口でないブロックの先頭 @test(a_loop_of_many_blocks_is_one_region) @test(the_compiler_and_both_runtime_paths_emit_the_same_block)
fn whole(blocks: &[sake_ssa::ir::Block], inlined: Option<&crate::region::Inlined>, wasm: Vec<u8>) -> Option<Block> {
    let start = blocks.first()?.start();
    // 番地は 32 ビットで回るので、終わりは入口からの長さで比べる。
    let copied = |at: usize| inlined.and_then(|inlined| inlined.callee.get(at).copied()).absent(Absent::PastEnd, false);
    let mut bytes = 0;
    for (at, block) in blocks.iter().enumerate() {
        if !copied(at) {
            bytes = bytes.max(block.end().wrapping_sub(start));
        }
    }
    // 続いて並ぶ写しが一つの呼び出し先。先頭が一番低い。
    let mut callees: Vec<crate::abi::Span> = Vec::new();
    let mut inside = false;
    for (at, block) in blocks.iter().enumerate() {
        if !copied(at) {
            inside = false;
            continue;
        }
        let end = block.end();
        match callees.last_mut().filter(|_| inside) {
            Some(last) => last.bytes = last.bytes.max(end.wrapping_sub(last.start)),
            None => callees.push(crate::abi::Span { start: block.start(), bytes: end.wrapping_sub(block.start()) }),
        }
        inside = true;
    }
    callees.sort_unstable_by_key(|span| (span.start, span.bytes));
    callees.dedup();
    let sync = blocks.iter().fold(crate::abi::Sync::INTEGER, |sync, block| sync.with(crate::abi::Sync::of(&block.effects)));
    let insts = blocks.iter().map(|block| block.steps.len()).sum();
    let joined = blocks.iter().skip(1).map(sake_ssa::ir::Block::start).collect();
    Some(Block { start, end: start.wrapping_add(bytes), insts, bytes, callees, wasm, joined, sync })
}

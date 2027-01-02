//! 作用。

use sake_cpu::inst::Trap;
use sake_cpu::{RegBits, Width};
use crate::isa::Operands;
use super::{Chunk, EffectId, Float, Span, Value, X87Step};

/// 作用: メモリのアクセス (番地はセグメントの基底を足した後) と、命令の例外。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 読み出し。
    Load {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
    },
    /// 書き込み。
    Store {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
        /// 値 (幅に切り詰めて書く)。
        value: Value,
    },
    /// 条件が 0 でなければ、命令は CPU の例外 `trap` になる (メモリを変えず、命令の前の状態で止まる)。
    Trap {
        /// 0 でなければ例外になる。
        when: Value,
        /// 例外 (EIP が命令の先頭の例外: #DE)。
        trap: Trap,
    },
    /// 8 か 16 バイトの読み出し (SSE の 64・128 ビットのメモリのオペランド)。一つのアクセスとして、全てを読むか
    /// 失敗する。値は返さず、すぐ後に続く [`Effect::LoadLane`] が 32 ビットの欄ごとに値を返す。
    LoadWide {
        /// 番地。
        addr: Value,
        /// 大きさ。
        span: Span,
    },
    /// すぐ前の広い読み出し (作用 `of`。間には欄の作用だけ) が読んだ 32 ビットの欄 `lane` (下位から)。失敗しない。
    /// 値は `Node::Load(作用の番号)`。
    LoadLane {
        /// 広い読み出しの作用の番号。
        of: EffectId,
        /// 欄 (0 から、大きさの欄の数の手前まで)。
        lane: u8,
    },
    /// 8 か 16 バイトの書き込み (SSE の 64・128 ビットのメモリのオペランド)。一つのアクセスとして、全てを書くか
    /// 何も書かずに失敗する。
    StoreWide {
        /// 番地。
        addr: Value,
        /// 書く 32 ビットの欄 (下位から)。
        chunk: Chunk,
    },
    /// XMM `xmm` の 32 ビットの欄 `lane` (0 が最下位) を読む。値は `Node::Load(作用の番号)`。
    XmmLoad {
        /// XMM の番号 (0 から 7)。
        xmm: RegBits,
        /// 欄 (0 から 3)。
        lane: u8,
    },
    /// XMM `xmm` の 32 ビットの欄 `lane` を `value` にする。
    XmmStore {
        /// XMM の番号 (0 から 7)。
        xmm: RegBits,
        /// 欄 (0 から 3)。
        lane: u8,
        /// 書く値。
        value: Value,
    },
    /// MXCSR を読む (STMXCSR)。値は `Node::Load(作用の番号)`。
    Mxcsr,
    /// SSE の浮動小数点の作用 (MXCSR を読み、例外のフラグを変えうるなら命令の前の状態で参照実行器へ抜ける)。
    Float(Float),
    /// x87 の待つ命令がメモリの相手を読む前の確かめ: 隠していない例外が待っていれば、命令の前の状態で #MF
    /// (参照実行器は読む前に確かめる)。
    X87Wait,
    /// x87 か MMX の命令の計算 ([`X87Step`])。x87 の状態の変更は命令の最後の作用の後で決まる。メモリへ書く命令は、この作用が
    /// 書く (命令の最後の作用)。
    X87(X87Step),
}

impl Effect {
    /// 使う値 (番地と、書き込みなら書く値)。
    ///
    /// # 契約
    /// - 後: 番地と、書き込みなら書く値 @test(simplify_is_equivalent_on_random_blocks)
    pub fn operands(self) -> Operands<6> {
        let used: [Option<Value>; 6] = match self {
            Self::Load { addr, width: _ } | Self::LoadWide { addr, span: _ } => [Some(addr), None, None, None, None, None],
            Self::LoadLane { of: _, lane: _ } | Self::XmmLoad { xmm: _, lane: _ } | Self::Mxcsr | Self::X87Wait => [None, None, None, None, None, None],
            Self::Store { addr, value, width: _ } => [Some(addr), Some(value), None, None, None, None],
            Self::StoreWide { addr, chunk: Chunk::Eight([a, b]) } => [Some(addr), Some(a), Some(b), None, None, None],
            Self::StoreWide { addr, chunk: Chunk::Sixteen([a, b, c, d]) } => [Some(addr), Some(a), Some(b), Some(c), Some(d), None],
            Self::Trap { when, trap: _ } => [Some(when), None, None, None, None, None],
            Self::XmmStore { value, xmm: _, lane: _ } | Self::Float(Float::FromInt { value, size: _, dst: _ }) => [Some(value), None, None, None, None, None],
            Self::Float(Float::Scalar { low, high, op: _, size: _, dst: _ } | Float::ToInt { low, high, size: _, fraction: _ } | Float::FromInts { values: [low, high], dst: _ } | Float::ToIntPair { values: [low, high], fraction: _, upper: _ } | Float::Resize { low, high, from: _, dst: _ } | Float::CompareFlags { low, high, size: _, signaling: _, a: _ } | Float::Shift { count: [low, high], op: _, lane: _, dst: _ }) => [Some(low), Some(high), None, None, None, None],
            Self::Float(Float::Packed { src: [a, b, c, d], op: _, size: _, dst: _ } | Float::Vector { src: [a, b, c, d], op: _, dst: _ }) => [Some(a), Some(b), Some(c), Some(d), None, None],
            Self::X87(step) => step.values().map(Some),
        };
        used.into_iter().flatten()
    }

    /// 値 (`Node::Load(作用の番号)`) を返す作用か (読み出し、XMM の欄と MXCSR の読み出し、整数への変換、FCOMI の形と FNSTSW AX、
    /// レジスタへ書く MMX の命令)。
    ///
    /// # 契約
    /// - 後: 読み出し・XMM の欄の読み出し・MXCSR の読み出し・整数への変換と、値を返す x87 の命令 (X87Step::yields) なら真 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub(crate) const fn yields(self) -> bool {
        match self {
            Effect::Load { .. } | Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::Mxcsr => true,
            Effect::Float(float) => float.yields(),
            Effect::X87(step) => step.yields(),
            Effect::LoadWide { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmStore { .. } | Effect::X87Wait => false,
        }
    }

    /// 命令の外から見える状態 (メモリか XMM) を書く作用か。書いた後の作用で命令が止まると書いた分が残るので、
    /// 命令の中でこれより後に置けるのは XMM の欄の書き込みだけ ([`Block::well_formed`])。
    ///
    /// x87 の作用はメモリへ書くものだけ (x87 の状態の変更は命令の最後の作用の後で決まる)。
    ///
    /// # 契約
    /// - 後: 書き込み・広い書き込み・XMM の欄の書き込み・XMM へ書く浮動小数点の作用・メモリへ書く x87 の作用なら真 @test(malformed_blocks_are_refused)
    #[must_use]
    pub(crate) const fn commits(self) -> bool {
        match self {
            Effect::Store { .. } | Effect::StoreWide { .. } | Effect::XmmStore { .. } => true,
            Effect::Float(float) => !float.yields(),
            Effect::X87(step) => step.writes(),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::Mxcsr | Effect::X87Wait => false,
        }
    }

    /// XMM か MXCSR を読み書きする作用か (それを含むブロックを走らせる呼び出しは、状態の記憶に XMM と MXCSR を写す)。
    ///
    /// # 契約
    /// - 後: XMM の欄の読み書きと MXCSR の読み出しと浮動小数点の作用なら真 @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[must_use]
    pub const fn touches_xmm(self) -> bool {
        match self {
            Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) => true,
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::X87Wait | Effect::X87(_) => false,
        }
    }

    /// x87 の状態を読み書きする作用か (それを含むブロックを走らせる呼び出しは、状態の記憶に x87 の状態を写す)。
    ///
    /// # 契約
    /// - 後: x87 の待つ確かめと x87 の命令の計算なら真 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[must_use]
    pub const fn touches_x87(self) -> bool {
        match self {
            Effect::X87Wait | Effect::X87(_) => true,
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) => false,
        }
    }

    /// メモリへの書き込み (書き込みか広い書き込みか、メモリへ書く x87 の作用) か。命令の最後の作用でなければならない
    /// ([`Block::well_formed`]): 書き込みが実行中のブロックの命令を変えると、最適化の段はその場で命令の後の状態で抜ける。
    ///
    /// # 契約
    /// - 後: 書き込みか広い書き込みかメモリへ書く x87 の作用なら真 @test(malformed_blocks_are_refused)
    #[must_use]
    pub(crate) const fn writes_memory(self) -> bool {
        match self {
            Effect::Store { .. } | Effect::StoreWide { .. } => true,
            Effect::X87(step) => step.writes(),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => false,
        }
    }

    /// メモリのアクセスの番地と幅 (例外は `None`)。
    ///
    /// # 契約
    /// - 拒む: 例外の作用なら `None`
    /// - 後: 読み出しと書き込みの番地と幅 @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub const fn access(self) -> Option<(Value, Width)> {
        match self {
            Effect::Load { width, addr } | Effect::Store { width, addr, value: _ } => Some((addr, width)),
            Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::StoreWide { .. } | Effect::Trap { when: _, trap: _ } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => None,
        }
    }
}

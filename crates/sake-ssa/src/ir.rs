//! 値・作用・statepoint・ブロック。
//!
//! 値は作った順に番号が付き、どの値も自分より前の値だけを使う。読み出しの値 ([`Node::Load`]) は
//! その作用の後でだけ決まり、作用の値 (番地と書く値) はその作用より前に作った値だけを使う。

use alloc::vec::Vec;
use core::ops::Range;

use sake_cpu::inst::{Atomicity, Trap};
use sake_cpu::{Reg, RegBits, Width};

use crate::isa::{Action, Entry, Isa, Operands, Statepoint, X86};

mod mmx;
mod ops;
mod sse;
pub mod vector;
mod x87;
pub use self::sse::{Arith, Chunk, Float, Span, Vector};
pub use self::mmx::LiftedMmx;
pub use self::ops::{Bin, Un, Wide};
pub use self::vector::{Kind, Lanes, NoVector, V128};
pub use self::x87::{Lifted, Moves, Unit, X87Step};

/// 値の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Value(pub u32);

impl Value {
    /// 値の表の位置。
    ///
    /// # 契約
    /// - 後: 値の表の位置 (番号をそのまま。収まらなければ usize::MAX で、どの表の外にもなる) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 番号は任意の 32 ビット。ブロックの表の中にあることは表ごとの関係で、一つの値の篩型には書けない
    #[must_use]
    #[flux_rs::spec(fn(Value) -> usize)]
    pub fn index(self) -> usize {
        position(self.0)
    }

    /// 値の表の位置 `at` の値の番号。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 位置 `at` の値の番号 (`index` で `at` に戻る) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 位置はどの値でも (収まらなければ拒む)
    #[must_use]
    #[flux_rs::spec(fn(usize) -> Option<Value>)]
    pub fn at(at: usize) -> Option<Value> {
        u32::try_from(at).ok().map(Value)
    }
}

/// 作用の番号 (ブロックの作用の列の位置)。値の番号 [`Value`] とも定数とも混ざらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub u32);

impl EffectId {
    /// 作用の列の位置。
    ///
    /// # 契約
    /// - 後: 作用の列の位置 (番号をそのまま。収まらなければ usize::MAX で、どの列の外にもなる) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 番号は任意の 32 ビット。ブロックの列の中にあることは列ごとの関係で、一つの番号の篩型には書けない
    #[must_use]
    #[flux_rs::spec(fn(EffectId) -> usize)]
    pub fn index(self) -> usize {
        position(self.0)
    }

    /// 作用の列の位置 `at` の番号。32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 位置 `at` の作用の番号 (`index` で `at` に戻る) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 位置はどの値でも (収まらなければ拒む)
    #[must_use]
    #[flux_rs::spec(fn(usize) -> Option<EffectId>)]
    pub fn at(at: usize) -> Option<EffectId> {
        u32::try_from(at).ok().map(EffectId)
    }
}

/// 32 ビットの番号の、表の位置。sake の動く機械 (32・64 ビット) では必ず収まる。収まらない機械では usize::MAX
/// になり、どの表の外にもなる (表を引く `get` が `None` を返す)。番号から位置への変換はここだけ。
///
/// # 契約
/// - 後: 番号 `number` の位置 (収まらなければ usize::MAX) @test(lifted_blocks_and_their_rewrites_match_the_reference)
///
/// 篩型で絞らない: 番号は任意の 32 ビット
#[flux_rs::spec(fn(u32) -> usize)]
pub(crate) fn position(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

/// 32 ビットの x86 のブロックの入口の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Input {
    /// レジスタ。
    Reg(Reg),
    /// EFLAGS。
    Flags,
    /// FS の基底。
    FsBase,
    /// GS の基底。
    GsBase,
}

/// 一つの値。`W` は一語、`I` は入口の状態、`V` は 128 ビットの値の演算 (既定は 32 ビットの x86)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node<W = u32, I = Input, V = NoVector> {
    /// 定数。
    Const(W),
    /// ブロックの入口の状態。
    Input(I),
    /// 作用 (番号) が読んだ値。
    Load(EffectId),
    /// 二項演算。
    Bin(Bin, Value, Value),
    /// 単項演算。
    Un(Un, Value),
    /// 条件 (0 でなければ成り立つ) で選ぶ。
    Select(Value, Value, Value),
    /// 二語を一語で割る (上位、下位、除数)。
    Wide(Wide, Value, Value, Value),
    /// 128 ビットの値を作るか使う演算。
    Packed(V),
}

impl<W, I, V> Node<W, I, V> {
    /// 定数なら、その数。
    ///
    /// # 契約
    /// - 拒む: 定数でなければ `None`
    /// - 後: 定数の数 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub fn constant(self) -> Option<W> {
        match self {
            Node::Const(k) => Some(k),
            Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => None,
        }
    }
}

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

/// 遅延したフラグの演算の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LazyKind {
    /// `a + b` (ADD・INC)。
    Add,
    /// `a - b` (SUB・CMP・DEC・NEG)。
    Sub,
    /// ビットごとの演算の結果 `a` (AND・OR・XOR・TEST)。
    Logic,
}

/// 遅延したフラグの演算: 種類・幅 (`B` は CPU の幅の型、既定は 32 ビットの x86) と、CF を前の値のまま残すか (INC・DEC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyOp<B = Width> {
    /// 種類。
    pub kind: LazyKind,
    /// 幅。
    pub width: B,
    /// CF を前の値のまま残すか。
    pub keeps_carry: bool,
}

impl<B: Copy> LazyOp<B> {
    /// 演算が決める EFLAGS のビット (STATUS、CF を残すなら CF を除く)。
    ///
    /// # 契約
    /// - 後: STATUS (CF を残すなら CF を除く) @test(lazy_flags_match_the_reference_alu)
    ///
    /// 篩型で絞らない: フラグのビットの並びをそのまま返し、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(LazyOp<B>) -> u32)]
    pub const fn defines(self) -> u32 {
        if self.keeps_carry { sake_cpu::Flags::STATUS & !sake_cpu::Flags::CF } else { sake_cpu::Flags::STATUS }
    }
}

impl LazyOp {
    /// 全ての演算 ([`LazyOp::code`] の順)。
    pub const ALL: [LazyOp; 18] = [
        LazyOp { kind: LazyKind::Add, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Add, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Add, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Add, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Sub, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Sub, width: Width::W32, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W8, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W8, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W16, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W16, keeps_carry: true },
        LazyOp { kind: LazyKind::Logic, width: Width::W32, keeps_carry: false },
        LazyOp { kind: LazyKind::Logic, width: Width::W32, keeps_carry: true },
    ];

    /// 状態の記憶に置く番号 (1 から 18、0 は「遅延していない」)。CF を残す演算は偶数 (下位ビットが 0)、CF を決める演算は奇数。
    ///
    /// # 契約
    /// - 後: 1 から 18 の番号 (ALL の位置 + 1、CF を残す演算は偶数) @test(lazy_codes_round_trip)
    #[must_use]
    #[flux_rs::spec(fn(LazyOp) -> u32{v: 1 <= v && v <= 18})]
    pub const fn code(self) -> u32 {
        let kind: u32 = match self.kind {
            LazyKind::Add => 1,
            LazyKind::Sub => 7,
            LazyKind::Logic => 13,
        };
        let width: u32 = match self.width {
            Width::W8 => 0,
            Width::W16 => 2,
            Width::W32 => 4,
        };
        let keeps: u32 = if self.keeps_carry { 1 } else { 0 };
        kind.wrapping_add(width).wrapping_add(keeps)
    }

    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 拒む: 1 から 18 でなければ `None`
    /// - 後: code の逆 @test(lazy_codes_round_trip)
    ///
    /// 篩型で絞らない: 番号は全ての値を受け付け、範囲の外は `None` で拒む (全関数)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<LazyOp>)]
    pub fn from_code(code: u32) -> Option<LazyOp> {
        LazyOp::ALL.into_iter().find(|op| op.code() == code)
    }

    /// 遅延したフラグを作った EFLAGS: `prior` の決めないビットはそのまま、決めるビットは参照実行器の alu の値。
    ///
    /// # 契約
    /// - 後: `prior` の defines の外のビット (常に 1 のビット 1 も `prior` のまま。Wasm の式と同じく足さない) と、sake-cpu の alu (add・sub・logic、引数は幅に切る) の状態フラグの defines のビットを合わせた値 @test(lazy_flags_match_the_reference_alu)
    ///
    /// 篩型で絞らない: フラグの値と引数は任意の 32 ビット (合わせはビット演算で、値は篩型に載らない)
    #[must_use]
    #[flux_rs::spec(fn(LazyOp, u32, u32, u32) -> u32)]
    pub const fn apply(self, a: u32, b: u32, prior: u32) -> u32 {
        let update = match self.kind {
            LazyKind::Add => sake_cpu::alu::add(self.width, a, b, false).1,
            LazyKind::Sub => sake_cpu::alu::sub(self.width, a, b, false).1,
            LazyKind::Logic => sake_cpu::alu::logic(self.width, a).1,
        };
        let defined = update.within(self.defines()).apply(sake_cpu::Flags::from_bits(prior)).bits();
        (prior & !self.defines()) | (defined & self.defines())
    }
}

/// 遅延したフラグ: statepoint の EFLAGS が `op.apply(a, b, prior)` と同じ値であること。最適化の段は、EFLAGS を
/// 作らずに演算と引数を状態へ置ける (読む所で作る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lazy<O = LazyOp> {
    /// 演算。
    pub op: O,
    /// 一つ目の引数 (論理演算は結果)。
    pub a: Value,
    /// 二つ目の引数 (論理演算は使わない)。
    pub b: Value,
    /// 演算の前の EFLAGS (演算が決めないビットだけを使う)。
    pub prior: Value,
}

impl<O> Lazy<O> {
    /// 使う値 (a、b、prior の順)。
    ///
    /// # 契約
    /// - 後: a、b、prior @test(simplify_is_equivalent_on_random_blocks)
    pub fn values(self) -> impl Iterator<Item = Value> {
        [self.a, self.b, self.prior].into_iter()
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: a、b、prior を `map` で置き換えた遅延したフラグ @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> Lazy<O> {
        Lazy { op: self.op, a: map(self.a), b: map(self.b), prior: map(self.prior) }
    }
}

/// 命令の後の状態 (statepoint)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// レジスタ ([`Reg::ALL`] の順)。
    pub regs: [Value; 8],
    /// EFLAGS。
    pub flags: Value,
    /// 次の命令のアドレス。
    pub eip: Value,
}

/// 一つの命令: 作用の範囲と、命令の後の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step<M: Isa = X86> {
    /// 作用の表のこの命令の範囲の始め。
    pub first: u32,
    /// 範囲の終わり (含まない)。
    pub end: u32,
    /// 命令の後の状態。
    pub after: M::State,
    /// 命令の作用が不可分な一組か (LOCK)。変換はこれを変えず、前後の読み出しを跨いで使い回さない。
    pub atomicity: Atomicity,
    /// 命令の後の EFLAGS (`after.flags`) を遅延した形でも表せるなら、その形。
    pub lazy: Option<Lazy<M::LazyOp>>,
}

impl<M: Isa> Step<M> {
    /// 命令の作用の番号の範囲。
    ///
    /// # 契約
    /// - 後: `first` から `end` の前までの番号 @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: 範囲の外の番号は作用の列を読む所が拒む
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Range<u32>)]
    pub const fn range(&self) -> Range<u32> {
        self.first..self.end
    }

    /// 命令の後の状態。CPU の種類を決めた所で欄 `after` の中を読むには、これを通す (docs/flux.md)。
    ///
    /// # 契約
    /// - 後: 欄 `after` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn after(&self) -> M::State {
        self.after
    }

    /// 命令の後の EFLAGS の遅延した形。[`Step::after`] と同じく、CPU の種類を決めた所ではこれを通す。
    ///
    /// # 契約
    /// - 拒む: 遅延した形で表せなければ `None`
    /// - 後: 欄 `lazy` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn lazy(&self) -> Option<Lazy<M::LazyOp>> {
        self.lazy
    }
}

/// ブロックが終わった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// 最後の命令が分岐・呼び出し・復帰だった。次のアドレスは最後の statepoint の EIP。
    Branch,
    /// 次の命令は読めて解読できたが、持ち上げの範囲の外だった (参照実行器か baseline が実行する)。
    Unlifted,
    /// 次の命令は読めないか解読できない (実行すると止まる)。
    Undecodable,
    /// 命令の数の上限に達した。
    Limit,
    /// 次の命令は境界の範囲 (API の入口) にある。
    Gate,
    /// 次の命令は x87 の命令でブロックは MMX の命令を持つか、その逆 (同じレジスタに重なる。次のブロックはこの命令から持ち上げる)。
    Shared,
}

/// 一つのブロック。`M` は CPU の種類 (既定は 32 ビットの x86)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block<M: Isa = X86> {
    /// 最初の命令のアドレス。
    pub start: M::Word,
    /// 最後の命令の次のアドレス (命令は `start` から `end` の手前までを続けて占める)。
    pub end: M::Word,
    /// 値。
    pub nodes: Vec<NodeOf<M>>,
    /// メモリの作用 (命令の順)。
    pub effects: Vec<M::Effect>,
    /// 命令。
    pub steps: Vec<Step<M>>,
    /// 終わった理由。
    pub stop: Stop,
}

/// CPU の種類 `M` のブロックの値。
pub type NodeOf<M> = Node<<M as Isa>::Word, <M as Isa>::Input, <M as Isa>::Lanes>;

impl<M: Isa> Block<M> {
    /// 値の定義。
    ///
    /// # 契約
    /// - 拒む: 値の番号が表の外なら `None`
    /// - 後: 値 `value` の定義 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn node(&self, value: Value) -> Option<NodeOf<M>> {
        self.node_at(value.index())
    }

    /// 値 `value` が定数なら、その数。
    ///
    /// # 契約
    /// - 拒む: 値が定数でないか、番号が表の外なら `None`
    /// - 後: 定数の数 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub fn constant(&self, value: Value) -> Option<M::Word> {
        self.node(value)?.constant()
    }

    /// 値の表の `at` 番目の定義。CPU の種類を決めた所では、欄 `nodes`・`effects`・`start` の代わりにこれと
    /// [`Block::effect`]・[`Block::start`] を通す (docs/flux.md)。
    ///
    /// # 契約
    /// - 拒む: `at` が表の外なら `None`
    /// - 後: `at` 番目の値の定義 @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: 表の長さはブロックごとに違い、外なら拒む
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize) -> Option<_>)]
    pub fn node_at(&self, at: usize) -> Option<NodeOf<M>> {
        self.nodes.get(at).copied()
    }

    /// 作用の表の `at` 番目の作用。
    ///
    /// # 契約
    /// - 拒む: `at` が表の外なら `None`
    /// - 後: `at` 番目の作用 @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: 表の長さはブロックごとに違い、外なら拒む
    #[must_use]
    #[flux_rs::spec(fn(&Self, usize) -> Option<M::Effect>)]
    pub fn effect(&self, at: usize) -> Option<M::Effect> {
        self.effects.get(at).copied()
    }

    /// 最初の命令の番地。
    ///
    /// # 契約
    /// - 後: 欄 `start` の値 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn start(&self) -> M::Word {
        self.start
    }

    /// 最後の命令の次の番地。
    ///
    /// # 契約
    /// - 後: 欄 `end` の値 @test(an_outline_agrees_with_the_lifted_block)
    #[must_use]
    pub const fn end(&self) -> M::Word {
        self.end
    }

    /// 命令 `step` の作用。
    ///
    /// # 契約
    /// - 拒む: 範囲が作用の列の外なら `None`
    /// - 後: 命令 `step` の作用の範囲 @test(malformed_blocks_are_refused)
    ///
    /// 篩型で絞らない: 作用の数は列の長さで、範囲が外なら拒む
    #[must_use]
    #[flux_rs::spec(fn(&Self, &Step<M>) -> Option<&[M::Effect]>)]
    pub fn effects_of(&self, step: &Step<M>) -> Option<&[M::Effect]> {
        self.effects.get(position(step.first)..position(step.end))
    }

    /// 作用と statepoint が使う値 (ブロックの外から見える値)。
    ///
    /// # 契約
    /// - 後: 作用の番地と書く値、各 statepoint の値と遅延したフラグの値 (ブロックの外から見える値) を、作用の順、次に命令の順で @test(simplify_is_equivalent_on_random_blocks)
    pub fn roots(&self) -> impl Iterator<Item = Value> + '_ {
        let effects = self.effects.iter().flat_map(|effect| effect.operands());
        let states = self.steps.iter().flat_map(|step| step.after.values().chain(step.lazy.into_iter().flat_map(Lazy::values)));
        effects.chain(states)
    }

    /// 各値が決まる時: 0 はブロックの入口、k + 1 は作用 k の後 (読み出しの値は、その作用の後で
    /// 決まる)。値の番号の約束が成り立たなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 値が前の値でない値を使うか、読み出しの値の作用が読み出しでないか、同じ作用の値が二つあれば `None`
    /// - 後: 各値が決まる時 (0 は入口、k + 1 は作用 k の後) @test(malformed_blocks_are_refused)
    ///
    /// 篩型で絞らない: 表の長さは値の数と同じだが、長さの関係は繰り返しの不変条件が要り篩型では追えない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<Vec<u32>>)]
    pub fn times(&self) -> Option<Vec<u32>> {
        let mut times: Vec<u32> = Vec::with_capacity(self.nodes.len());
        let mut loaded = alloc::vec![false; self.effects.len()];
        for (at, node) in self.nodes.iter().enumerate() {
            let before = |value: Value| (value.index() < at).then(|| times.get(value.index()).copied()).flatten();
            let time = match *node {
                Node::Const(_) | Node::Input(_) => 0,
                Node::Load(effect) => {
                    let k = effect.index();
                    let once = loaded.get_mut(k)?;
                    if *once || !self.effects.get(k).is_some_and(|effect| effect.yields()) {
                        return None;
                    }
                    *once = true;
                    effect.0.checked_add(1)?
                }
                Node::Bin(_, a, b) => before(a)?.max(before(b)?),
                Node::Un(_, a) => before(a)?,
                Node::Select(c, a, b) | Node::Wide(_, c, a, b) => before(c)?.max(before(a)?).max(before(b)?),
                Node::Packed(op) => {
                    let mut time = 0;
                    for value in op.operands().into_iter().flatten() {
                        time = before(value)?.max(time);
                    }
                    time
                }
            };
            times.push(time);
        }
        Some(times)
    }

    /// 値の番号を、決まる時 ([`Block::times`]) の順に並べたもの (同じ時なら番号の順) と、その時。
    /// 値の番号の約束が成り立たなければ `None`。
    ///
    /// # 契約
    /// - 拒む: times と同じ
    /// - 後: 値の番号を決まる時の順 (同じ時なら番号の順) に並べたものと、その時 @test(malformed_blocks_are_refused)
    ///
    /// 篩型で絞らない: 並べた番号と時の表の長さは値の数と同じだが、長さの関係は繰り返しの不変条件が要り篩型では追えない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<(Vec<usize>, Vec<u32>)>)]
    pub fn schedule(&self) -> Option<(Vec<usize>, Vec<u32>)> {
        let times = self.times()?;
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
        Some((order, times))
    }

    /// 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は作用 k より前に決まる値
    /// だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 ([`Effect::commits`]) の後は
    /// XMM の欄の書き込みだけで (書いた後に命令が止まらない)、メモリへの書き込みは範囲の最後に一つまでで、
    /// x87 の命令と MMX の命令は混ざらず ([`Unit`])、statepoint はその命令までに決まる値だけを使う。
    ///
    /// # 契約
    /// - 後: 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は時 k までに決まる値だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 (Effect::commits) の後は XMM の欄の書き込みだけで、メモリへの書き込みは範囲の最後に一つまでで、x87 の命令と MMX の命令は混ざらず、statepoint はその命令の範囲の終わりまでに決まる値だけを使う @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn well_formed(&self) -> bool {
        self.checked_times().is_some()
    }

    /// 値の番号と作用・各 statepoint を検査し、その検査に使った時の表を返す。
    /// 呼び出し側から表を受け取らないので、別のブロックの検査結果は使えない。
    ///
    /// # 契約
    /// - 拒む: well_formed でないブロックは None
    /// - 後: well_formed なブロックについてのみ times と同じ表を返す @test(malformed_blocks_are_refused)
    ///
    /// 篩型で絞らない: 表の長さは値の数と同じだが、長さの関係は繰り返しの不変条件が要り篩型では追えない
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<Vec<u32>>)]
    pub fn checked_times(&self) -> Option<Vec<u32>> {
        self.times().filter(|times| self.effects_and_states_ok(times))
    }

    /// 値の種類 (値の番号の順)。
    ///
    /// # 契約
    /// - 後: 値ごとに、一語か 128 ビットか @test(blocks_that_confuse_words_and_vectors_are_refused)
    #[must_use]
    pub fn kinds(&self) -> Vec<Kind> {
        self.nodes
            .iter()
            .map(|node| match *node {
                Node::Input(input) => input.kind(),
                Node::Load(k) => self.effects.get(k.index()).map_or(Kind::Word, |effect| effect.kind()),
                Node::Packed(op) => op.kind(),
                Node::Const(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => Kind::Word,
            })
            .collect()
    }

    /// 値を使う所が、どこも値の種類 (一語か 128 ビットか) と合うか。
    ///
    /// # 契約
    /// - 後: 値・作用・statepoint・遅延したフラグの使う値の種類が、どれも使う所の種類と等しければ真 @test(blocks_that_confuse_words_and_vectors_are_refused)
    fn kinds_ok(&self) -> bool {
        if !M::Lanes::ANY {
            return true;
        }
        let kinds = self.kinds();
        let is = |value: Value, kind: Kind| kinds.get(value.index()) == Some(&kind);
        let nodes = self.nodes.iter().all(|node| match *node {
            Node::Const(_) | Node::Input(_) | Node::Load(_) => true,
            Node::Bin(_, a, b) => is(a, Kind::Word) && is(b, Kind::Word),
            Node::Un(_, a) => is(a, Kind::Word),
            Node::Select(c, a, b) | Node::Wide(_, c, a, b) => is(c, Kind::Word) && is(a, Kind::Word) && is(b, Kind::Word),
            Node::Packed(op) => op.operands().into_iter().flatten().enumerate().all(|(at, value)| is(value, op.operand(at))),
        });
        let effects = self.effects.iter().all(|effect| effect.operands().enumerate().all(|(at, value)| is(value, effect.operand(at))));
        let steps = self.steps.iter().all(|step| step.after.values().enumerate().all(|(at, value)| is(value, M::State::operand(at))) && step.lazy.into_iter().flat_map(Lazy::values).all(|value| is(value, Kind::Word)));
        nodes && effects && steps
    }

    /// 作用の範囲・順と statepoint の値を確かめる。
    ///
    /// # 契約
    /// - 前: times はこのブロックの times が返した表 @caller
    /// - 後: 作用と statepoint が well_formed の約束を守っていれば真
    ///
    /// 篩型で絞らない: 表はどの長さも受け付け、外へ出る読みは get が None で拒む (前の約束は呼ぶ側の文書)
    #[flux_rs::spec(fn(&Self, &[u32]) -> bool)]
    fn effects_and_states_ok(&self, times: &[u32]) -> bool {
        let time = |value: Value| times.get(value.index()).copied();
        // 番号が 32 ビットに収まらない作用は、値からも欄の読み出しからも指せないので約束を守らない。
        let effects_ok = self.effects.iter().enumerate().all(|(k, effect)| EffectId::at(k).is_some_and(|k| effect.operands().all(|value| time(value).is_some_and(|t| t <= k.0))));
        let mut expected = 0u32;
        for step in &self.steps {
            if step.first != expected || step.end < step.first {
                return false;
            }
            if self.effects_of(step).is_none() {
                return false;
            }
            if !step.after.values().chain(step.lazy.into_iter().flat_map(Lazy::values)).all(|value| time(value).is_some_and(|t| t <= step.end)) {
                return false;
            }
            expected = step.end;
        }
        self.kinds_ok() && effects_ok && usize::try_from(expected).ok() == Some(self.effects.len()) && M::Effect::ordered(&self.effects, self.steps.iter().filter_map(|step| self.effects_of(step)))
    }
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
            Self::Float(Float::Scalar { low, high, op: _, size: _, dst: _ } | Float::ToInt { low, high, size: _, truncate: _ } | Float::FromInts { values: [low, high], dst: _ } | Float::Resize { low, high, from: _, dst: _ } | Float::CompareFlags { low, high, size: _, signaling: _, a: _ } | Float::Shift { count: [low, high], op: _, lane: _, dst: _ }) => [Some(low), Some(high), None, None, None, None],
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
    pub const fn yields(self) -> bool {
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
    pub const fn commits(self) -> bool {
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
    pub const fn writes_memory(self) -> bool {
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

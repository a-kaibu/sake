//! 値・作用・statepoint・ブロック。
//!
//! 値は作った順に番号が付き、どの値も自分より前の値だけを使う。読み出しの値 ([`Node::Load`]) は
//! その作用の後でだけ決まり、作用の値 (番地と書く値) はその作用より前に作った値だけを使う。

use alloc::vec::Vec;

use sake_cpu::inst::{Atomicity, Trap};
use sake_cpu::{Reg, RegBits, Width};

mod mmx;
mod sse;
mod x87;
pub use self::mmx::{LiftedMmx, MmxStep};
pub use self::sse::{Arith, Chunk, Float, Span};
pub use self::x87::{Lifted, Moves, X87Step};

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

/// ブロックの入口の状態。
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

listed! {
/// 32 ビットの二項演算。シフトの量は下位 5 ビット。比較は 0 か 1。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bin {
    /// 和 (2^32 を法とする)。
    Add,
    /// 差 (2^32 を法とする)。
    Sub,
    /// ビットごとの積。
    And,
    /// ビットごとの和。
    Or,
    /// ビットごとの排他的和。
    Xor,
    /// 左シフト。
    Shl,
    /// 論理右シフト。
    Shr,
    /// 算術右シフト。
    Sar,
    /// 等しければ 1。
    Eq,
    /// 符号なしで小さければ 1。
    Ult,
    /// 符号つきで小さければ 1。
    Slt,
    /// 積 (2^32 を法とする)。
    Mul,
    /// 符号つきの 64 ビットの積の上位 32 ビット。
    MulHigh,
    /// 符号なしの 64 ビットの積の上位 32 ビット。
    MulHighU,
}
}

impl Bin {
    /// 値。
    ///
    /// # 契約
    /// - 後: 32 ビットの演算の値 (和・差・積は 2^32 を法とし、上位の積は符号つきの 64 ビットの積の上位 32 ビット、シフトの量は下位 5 ビット、比較は 0 か 1) @test(smt_operations_mean_what_eval_computes)
    ///
    /// 篩型で絞らない: 演算の値は引数に応じた任意の 32 ビット (比較だけ 0 か 1 だが、種類ごとの結果は列挙の篩型が要る)
    #[must_use]
    #[flux_rs::spec(fn(Bin, u32, u32) -> u32)]
    pub const fn apply(self, a: u32, b: u32) -> u32 {
        match self {
            Bin::Add => a.wrapping_add(b),
            Bin::Sub => a.wrapping_sub(b),
            Bin::And => a & b,
            Bin::Or => a | b,
            Bin::Xor => a ^ b,
            Bin::Shl => a.wrapping_shl(b),
            Bin::Shr => a.wrapping_shr(b),
            Bin::Sar => a.cast_signed().wrapping_shr(b).cast_unsigned(),
            Bin::Eq => bit(a == b),
            Bin::Ult => bit(a < b),
            Bin::Slt => bit(a.cast_signed() < b.cast_signed()),
            Bin::Mul => a.wrapping_mul(b),
            Bin::MulHigh => sake_cpu::alu::imul(sake_cpu::Width::W32, a, b).0.high,
            Bin::MulHighU => sake_cpu::alu::mul(sake_cpu::Width::W32, a, b).0.high,
        }
    }

    /// 二つの引数を入れ替えても値が変わらないか。
    ///
    /// # 契約
    /// - 後: 二つの引数を入れ替えても値が変わらないか (和・ビットごとの積と和・排他的和・等しい・積・上位の積) @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn commutes(self) -> bool {
        match self {
            Bin::Add | Bin::And | Bin::Or | Bin::Xor | Bin::Eq | Bin::Mul | Bin::MulHigh | Bin::MulHighU => true,
            Bin::Sub | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Ult | Bin::Slt => false,
        }
    }
}

listed! {
/// 単項演算 (32 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Un {
    /// 下から続く 0 のビットの数 (0 なら 32)。
    Ctz,
    /// 上から続く 0 のビットの数 (0 なら 32)。
    Clz,
}
}

impl Un {
    /// 値。
    ///
    /// # 契約
    /// - 後: 下か上から続く 0 のビットの数 (0 なら 32、Wasm の i32.ctz・i32.clz と同じ) @test(smt_operations_mean_what_eval_computes)
    #[must_use]
    #[flux_rs::spec(fn(Un, u32) -> u32{v: v <= 32})]
    pub const fn apply(self, a: u32) -> u32 {
        match self {
            Un::Ctz => a.trailing_zeros(),
            Un::Clz => a.leading_zeros(),
        }
    }
}

listed! {
/// 64 ビットを 32 ビットで割る演算 (`hi:lo` を `divisor` で割る。DIV・IDIV の 32 ビットの形)。割り算が
/// #DE になる入力 ([`sake_cpu::alu::div`]・[`sake_cpu::alu::idiv`] の誤り) では商と余りは 0、溢れの判定は
/// 0 で割るときは 0 (0 で割ることは `divisor == 0` で別に問う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wide {
    /// 符号なしの商。
    DivU,
    /// 符号なしの余り。
    RemU,
    /// 符号つきの商 (0 の方向へ丸める)。
    DivS,
    /// 符号つきの余り (被除数と同じ符号)。
    RemS,
    /// 符号なしの商が 32 ビットに収まらなければ 1 (除数が 0 なら 0)。
    OverU,
    /// 符号つきの商が 32 ビットに収まらなければ 1 (除数が 0 なら 0)。
    OverS,
}
}

impl Wide {
    /// 値。
    ///
    /// # 契約
    /// - 後: `hi:lo` を `divisor` で割った商・余り (#DE になる入力では 0)、または商が収まらないか (除数が 0 なら 0)。sake-cpu の alu::div・alu::idiv (32 ビット) と同じ @test(smt_operations_mean_what_eval_computes)
    ///
    /// 篩型で絞らない: 商と余りは引数に応じた任意の 32 ビット (溢れの判定は 0 か 1 だが、種類ごとの結果は列挙の篩型が要る)
    #[must_use]
    #[flux_rs::spec(fn(Wide, u32, u32, u32) -> u32)]
    pub const fn apply(self, hi: u32, lo: u32, divisor: u32) -> u32 {
        let width = sake_cpu::Width::W32;
        let result = match self {
            Wide::DivU | Wide::RemU | Wide::OverU => sake_cpu::alu::div(width, lo, hi, divisor),
            Wide::DivS | Wide::RemS | Wide::OverS => sake_cpu::alu::idiv(width, lo, hi, divisor),
        };
        match (self, result) {
            (Wide::DivU | Wide::DivS, Ok((pair, _))) => pair.low,
            (Wide::RemU | Wide::RemS, Ok((pair, _))) => pair.high,
            (Wide::OverU | Wide::OverS, Err(sake_cpu::alu::DivideError::Overflow)) => 1,
            (Wide::DivU | Wide::DivS | Wide::RemU | Wide::RemS, Err(_)) | (Wide::OverU | Wide::OverS, Ok(_) | Err(sake_cpu::alu::DivideError::ByZero)) => 0,
        }
    }
}

/// 真なら 1。
///
/// # 契約
/// - 後: `condition` が真なら 1、偽なら 0 @flux
#[flux_rs::spec(fn(bool) -> u32{v: v <= 1})]
const fn bit(condition: bool) -> u32 {
    if condition { 1 } else { 0 }
}

/// 一つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node {
    /// 定数。
    Const(u32),
    /// ブロックの入口の状態。
    Input(Input),
    /// 作用 (番号) が読んだ値。
    Load(EffectId),
    /// 二項演算。
    Bin(Bin, Value, Value),
    /// 単項演算。
    Un(Un, Value),
    /// 条件 (0 でなければ成り立つ) で選ぶ。
    Select(Value, Value, Value),
    /// 64 ビットを 32 ビットで割る (上位、下位、除数)。
    Wide(Wide, Value, Value, Value),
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
    /// SSE の浮動小数点の作用 (MXCSR を読み、例外のフラグを変えうるなら命令の前の状態で参照実行器へ抜ける)。
    Float(Float),
    /// x87 の待つ命令がメモリの相手を読む前の確かめ: 隠していない例外が待っていれば、命令の前の状態で #MF
    /// (参照実行器は読む前に確かめる)。
    X87Wait,
    /// x87 の命令の計算 ([`X87Step`])。x87 の状態の変更は命令の最後の作用の後で決まる。メモリへ書く命令は、この作用が
    /// 書く (命令の最後の作用)。
    X87(X87Step),
    /// MMX の命令 ([`MmxStep`])。待っている例外の確かめとメモリの相手の読み書きも、この作用が行う (命令の唯一の作用)。
    Mmx(MmxStep),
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

/// 遅延したフラグの演算: 種類・幅と、CF を前の値のまま残すか (INC・DEC)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyOp {
    /// 種類。
    pub kind: LazyKind,
    /// 幅。
    pub width: Width,
    /// CF を前の値のまま残すか。
    pub keeps_carry: bool,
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

    /// 演算が決める EFLAGS のビット (STATUS、CF を残すなら CF を除く)。
    ///
    /// # 契約
    /// - 後: STATUS (CF を残すなら CF を除く) @test(lazy_flags_match_the_reference_alu)
    ///
    /// 篩型で絞らない: フラグのビットの並びをそのまま返し、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(LazyOp) -> u32)]
    pub const fn defines(self) -> u32 {
        if self.keeps_carry { sake_cpu::Flags::STATUS & !sake_cpu::Flags::CF } else { sake_cpu::Flags::STATUS }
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
pub struct Lazy {
    /// 演算。
    pub op: LazyOp,
    /// 一つ目の引数 (論理演算は結果)。
    pub a: Value,
    /// 二つ目の引数 (論理演算は使わない)。
    pub b: Value,
    /// 演算の前の EFLAGS (演算が決めないビットだけを使う)。
    pub prior: Value,
}

impl Lazy {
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
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> Lazy {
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
pub struct Step {
    /// 作用の表のこの命令の範囲の始め。
    pub first: u32,
    /// 範囲の終わり (含まない)。
    pub end: u32,
    /// 命令の後の状態。
    pub after: State,
    /// 命令の作用が不可分な一組か (LOCK)。変換はこれを変えず、前後の読み出しを跨いで使い回さない。
    pub atomicity: Atomicity,
    /// 命令の後の EFLAGS (`after.flags`) を遅延した形でも表せるなら、その形。
    pub lazy: Option<Lazy>,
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
    /// 次の命令は x87 と MMX の間を移る: 同じレジスタを、x87 の命令は浮動小数点数、MMX の命令は 64 ビットの並びとして持つので、
    /// 一つのブロックはどちらか一方だけを含む (次の命令から次のブロックが始まる)。
    Switch,
}

/// 一つのブロック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// 最初の命令のアドレス。
    pub start: u32,
    /// 最後の命令の次のアドレス (命令は `start` から `end` の手前までを続けて占める)。
    pub end: u32,
    /// 値。
    pub nodes: Vec<Node>,
    /// メモリの作用 (命令の順)。
    pub effects: Vec<Effect>,
    /// 命令。
    pub steps: Vec<Step>,
    /// 終わった理由。
    pub stop: Stop,
}

impl Block {
    /// 値の定義。
    ///
    /// # 契約
    /// - 拒む: 値の番号が表の外なら `None`
    /// - 後: 値 `value` の定義 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn node(&self, value: Value) -> Option<Node> {
        self.nodes.get(value.index()).copied()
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
    #[flux_rs::spec(fn(&Block) -> Option<Vec<u32>>)]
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
    #[flux_rs::spec(fn(&Block) -> Option<(Vec<usize>, Vec<u32>)>)]
    pub fn schedule(&self) -> Option<(Vec<usize>, Vec<u32>)> {
        let times = self.times()?;
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
        Some((order, times))
    }

    /// 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は作用 k より前に決まる値
    /// だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 ([`Effect::commits`]) の後は
    /// XMM の欄の書き込みだけで (書いた後に命令が止まらない)、メモリへの書き込みは範囲の最後に一つまでで、
    /// x87 と MMX の命令は一方だけで、statepoint はその命令までに決まる値だけを使う。
    ///
    /// # 契約
    /// - 後: 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は時 k までに決まる値だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の中で書く作用 (Effect::commits) の後は XMM の欄の書き込みだけで、メモリへの書き込みは範囲の最後に一つまでで、x87 と MMX の命令は一方だけで、statepoint はその命令の範囲の終わりまでに決まる値だけを使う @test(malformed_blocks_are_refused)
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
    #[flux_rs::spec(fn(&Block) -> Option<Vec<u32>>)]
    pub fn checked_times(&self) -> Option<Vec<u32>> {
        self.times().filter(|times| self.effects_and_states_ok(times))
    }

    /// 作用の範囲・順と statepoint の値を確かめる。
    ///
    /// # 契約
    /// - 前: times はこのブロックの times が返した表 @caller
    /// - 後: 作用と statepoint が well_formed の約束を守っていれば真
    ///
    /// 篩型で絞らない: 表はどの長さも受け付け、外へ出る読みは get が None で拒む (前の約束は呼ぶ側の文書)
    #[flux_rs::spec(fn(&Block, &[u32]) -> bool)]
    fn effects_and_states_ok(&self, times: &[u32]) -> bool {
        let time = |value: Value| times.get(value.index()).copied();
        // 番号が 32 ビットに収まらない作用は、値からも欄の読み出しからも指せないので約束を守らない。
        let effects_ok = self.effects.iter().enumerate().all(|(k, effect)| EffectId::at(k).is_some_and(|k| effect.operands().all(|value| time(value).is_some_and(|t| t <= k.0))));
        // 欄の読み出しは、すぐ前の広い読み出し (間には欄の読み出しだけ) の欄の数の中を読む。
        let mut wide: Option<(EffectId, Span)> = None;
        for (k, effect) in self.effects.iter().enumerate() {
            match *effect {
                Effect::LoadWide { addr: _, span } => wide = EffectId::at(k).map(|k| (k, span)),
                Effect::LoadLane { of, lane } => {
                    if !wide.is_some_and(|(at, span)| at == of && lane < span.lanes()) {
                        return false;
                    }
                }
                Effect::Load { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_) => wide = None,
            }
        }
        // 一つのブロックは x87 の命令と MMX の命令の一方だけを含む (Stop::Switch)。
        if self.effects.iter().any(|effect| matches!(effect, Effect::X87(_))) && self.effects.iter().any(|effect| matches!(effect, Effect::Mmx(_))) {
            return false;
        }
        let mut expected = 0u32;
        for step in &self.steps {
            if step.first != expected || step.end < step.first {
                return false;
            }
            let range = usize::try_from(step.first).ok().zip(usize::try_from(step.end).ok());
            let Some(effects) = range.and_then(|(first, end)| self.effects.get(first..end)) else { return false };
            // 書いた後に置けるのは XMM の欄の書き込みだけで、メモリへの書き込みは最後の作用。
            let committed = effects.iter().position(|effect| effect.commits()).map_or(&[][..], |at| effects.get(at.saturating_add(1)..).unwrap_or(&[]));
            if committed.iter().any(|effect| !matches!(effect, Effect::XmmStore { .. })) {
                return false;
            }
            if effects.iter().rev().skip(1).any(|effect| effect.writes_memory()) {
                return false;
            }
            if !step.after.values().chain(step.lazy.into_iter().flat_map(Lazy::values)).all(|value| time(value).is_some_and(|t| t <= step.end)) {
                return false;
            }
            expected = step.end;
        }
        effects_ok && usize::try_from(expected).ok() == Some(self.effects.len())
    }
}

impl Effect {
    /// 使う値 (番地と、書き込みなら書く値)。
    ///
    /// # 契約
    /// - 後: 番地と、書き込みなら書く値 @test(simplify_is_equivalent_on_random_blocks)
    pub fn operands(self) -> impl Iterator<Item = Value> {
        let used: [Option<Value>; 5] = match self {
            Self::Load { addr, width: _ } | Self::LoadWide { addr, span: _ } => [Some(addr), None, None, None, None],
            Self::LoadLane { of: _, lane: _ } | Self::XmmLoad { xmm: _, lane: _ } | Self::X87Wait => [None, None, None, None, None],
            Self::Store { addr, value, width: _ } | Self::Mmx(MmxStep { addr, value, op: _, at: _, len: _ }) => [Some(addr), Some(value), None, None, None],
            Self::StoreWide { addr, chunk: Chunk::Eight([a, b]) } => [Some(addr), Some(a), Some(b), None, None],
            Self::StoreWide { addr, chunk: Chunk::Sixteen([a, b, c, d]) } => [Some(addr), Some(a), Some(b), Some(c), Some(d)],
            Self::Trap { when, trap: _ } => [Some(when), None, None, None, None],
            Self::XmmStore { value, xmm: _, lane: _ } | Self::Float(Float::FromInt { value, size: _, dst: _ }) => [Some(value), None, None, None, None],
            Self::Float(Float::Scalar { low, high, op: _, size: _, dst: _ } | Float::ToInt { low, high, size: _, truncate: _ }) => [Some(low), Some(high), None, None, None],
            Self::Float(Float::Packed { src: [a, b, c, d], op: _, size: _, dst: _ }) => [Some(a), Some(b), Some(c), Some(d), None],
            Self::X87(step) => step.values().map(Some),
        };
        used.into_iter().flatten()
    }

    /// 値 (`Node::Load(作用の番号)`) を返す作用か (読み出し、XMM の欄の読み出し、整数への変換、FCOMI の形と FNSTSW AX)。
    ///
    /// # 契約
    /// - 後: 読み出し・XMM の欄の読み出し・整数への変換と、値を返す x87 と MMX の命令 (X87Step::yields・MmxStep::yields) なら真 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn yields(self) -> bool {
        match self {
            Effect::Load { .. } | Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::Float(Float::ToInt { .. }) => true,
            Effect::X87(step) => step.yields(),
            Effect::Mmx(step) => step.yields(),
            Effect::LoadWide { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmStore { .. } | Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::Packed { .. }) | Effect::X87Wait => false,
        }
    }

    /// 命令の外から見える状態 (メモリか XMM) を書く作用か。書いた後の作用で命令が止まると書いた分が残るので、
    /// 命令の中でこれより後に置けるのは XMM の欄の書き込みだけ ([`Block::well_formed`])。
    ///
    /// x87 の作用はメモリへ書くものだけ (x87 の状態の変更は命令の最後の作用の後で決まる)。
    ///
    /// # 契約
    /// - 後: 書き込み・広い書き込み・XMM の欄の書き込み・XMM へ書く浮動小数点の作用・メモリへ書く x87 と MMX の作用なら真 @test(malformed_blocks_are_refused)
    #[must_use]
    pub const fn commits(self) -> bool {
        match self {
            Effect::Store { .. } | Effect::StoreWide { .. } | Effect::XmmStore { .. } | Effect::Float(Float::Scalar { .. } | Float::FromInt { .. } | Float::Packed { .. }) => true,
            Effect::X87(step) => step.writes(),
            Effect::Mmx(step) => step.writes(),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::Float(Float::ToInt { .. }) | Effect::X87Wait => false,
        }
    }

    /// XMM か MXCSR を読み書きする作用か (それを含むブロックを走らせる呼び出しは、状態の記憶に XMM と MXCSR を写す)。
    ///
    /// # 契約
    /// - 後: XMM の欄の読み書きと浮動小数点の作用なら真 @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[must_use]
    pub const fn touches_xmm(self) -> bool {
        match self {
            Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) => true,
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_) => false,
        }
    }

    /// x87 の状態を読み書きする作用か (それを含むブロックを走らせる呼び出しは、状態の記憶に x87 の状態を写す)。
    ///
    /// # 契約
    /// - 後: x87 の待つ確かめと x87・MMX の命令なら真 @test(x87_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(mmx_blocks_run_the_same_as_the_reference_in_the_optimizing_tier)
    #[must_use]
    pub const fn touches_x87(self) -> bool {
        match self {
            Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_) => true,
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) => false,
        }
    }

    /// メモリへの書き込み (書き込みか広い書き込みか、メモリへ書く x87 の作用) か。命令の最後の作用でなければならない
    /// ([`Block::well_formed`]): 書き込みが実行中のブロックの命令を変えると、最適化の段はその場で命令の後の状態で抜ける。
    ///
    /// # 契約
    /// - 後: 書き込みか広い書き込みかメモリへ書く x87 と MMX の作用なら真 @test(malformed_blocks_are_refused)
    #[must_use]
    pub const fn writes_memory(self) -> bool {
        match self {
            Effect::Store { .. } | Effect::StoreWide { .. } => true,
            Effect::X87(step) => step.writes(),
            Effect::Mmx(step) => step.writes(),
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait => false,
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
            Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::StoreWide { .. } | Effect::Trap { when: _, trap: _ } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_) => None,
        }
    }
}

impl State {
    /// 使う値 (レジスタ、EFLAGS、EIP の順)。
    ///
    /// # 契約
    /// - 後: レジスタ (Reg::ALL の順)、EFLAGS、EIP の値 @test(simplify_is_equivalent_on_random_blocks)
    pub fn values(self) -> impl Iterator<Item = Value> {
        self.regs.into_iter().chain([self.flags, self.eip])
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: 全ての値を `map` で (values と同じ順に) 置き換えた状態 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { regs: self.regs.map(&mut map), flags: map(self.flags), eip: map(self.eip) }
    }
}

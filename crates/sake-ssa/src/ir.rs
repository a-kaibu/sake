//! 値・作用・statepoint・ブロック。
//!
//! 値は作った順に番号が付き、どの値も自分より前の値だけを使う。読み出しの値 ([`Node::Load`]) は
//! その作用の後でだけ決まり、作用の値 (番地と書く値) はその作用より前に作った値だけを使う。

use alloc::vec::Vec;

use sake_cpu::inst::{Atomicity, Trap};
use sake_cpu::{Reg, Width};

/// 値の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Value(pub u32);

impl Value {
    /// 値の表の位置。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 値の表の位置 (番号をそのまま。収まらなければ usize::MAX で、どの表の外にもなる) @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn index(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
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

impl Bin {
    /// 全ての演算。
    pub const ALL: [Bin; 14] = [Bin::Add, Bin::Sub, Bin::And, Bin::Or, Bin::Xor, Bin::Shl, Bin::Shr, Bin::Sar, Bin::Eq, Bin::Ult, Bin::Slt, Bin::Mul, Bin::MulHigh, Bin::MulHighU];

    /// 値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 32 ビットの演算の値 (和・差・積は 2^32 を法とし、上位の積は符号つきの 64 ビットの積の上位 32 ビット、シフトの量は下位 5 ビット、比較は 0 か 1) @test(smt_operations_mean_what_eval_computes)
    #[must_use]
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
    /// - 前: なし
    /// - 後: 二つの引数を入れ替えても値が変わらないか (和・ビットごとの積と和・排他的和・等しい・積・上位の積) @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn commutes(self) -> bool {
        match self {
            Bin::Add | Bin::And | Bin::Or | Bin::Xor | Bin::Eq | Bin::Mul | Bin::MulHigh | Bin::MulHighU => true,
            Bin::Sub | Bin::Shl | Bin::Shr | Bin::Sar | Bin::Ult | Bin::Slt => false,
        }
    }
}

/// 単項演算 (32 ビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Un {
    /// 下から続く 0 のビットの数 (0 なら 32)。
    Ctz,
    /// 上から続く 0 のビットの数 (0 なら 32)。
    Clz,
}

impl Un {
    /// 全ての演算。
    pub const ALL: [Un; 2] = [Un::Ctz, Un::Clz];

    /// 値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 下か上から続く 0 のビットの数 (0 なら 32、Wasm の i32.ctz・i32.clz と同じ) @test(smt_operations_mean_what_eval_computes)
    #[must_use]
    pub const fn apply(self, a: u32) -> u32 {
        match self {
            Un::Ctz => a.trailing_zeros(),
            Un::Clz => a.leading_zeros(),
        }
    }
}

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

impl Wide {
    /// 全ての演算。
    pub const ALL: [Wide; 6] = [Wide::DivU, Wide::RemU, Wide::DivS, Wide::RemS, Wide::OverU, Wide::OverS];

    /// 値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `hi:lo` を `divisor` で割った商・余り (#DE になる入力では 0)、または商が収まらないか (除数が 0 なら 0)。sake-cpu の alu::div・alu::idiv (32 ビット) と同じ @test(smt_operations_mean_what_eval_computes)
    #[must_use]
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
/// - 前: なし
/// - 後: `condition` が真なら 1、偽なら 0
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
    Load(u32),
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
    /// - 前: なし
    /// - 後: 1 から 18 の番号 (ALL の位置 + 1、CF を残す演算は偶数) @test(lazy_codes_round_trip)
    #[must_use]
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
    /// - 前: なし
    /// - 拒む: 1 から 18 でなければ `None`
    /// - 後: code の逆 @test(lazy_codes_round_trip)
    #[must_use]
    pub fn from_code(code: u32) -> Option<LazyOp> {
        LazyOp::ALL.into_iter().find(|op| op.code() == code)
    }

    /// 演算が決める EFLAGS のビット (STATUS、CF を残すなら CF を除く)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: STATUS (CF を残すなら CF を除く) @test(lazy_flags_match_the_reference_alu)
    #[must_use]
    pub const fn defines(self) -> u32 {
        if self.keeps_carry { sake_cpu::Flags::STATUS & !sake_cpu::Flags::CF } else { sake_cpu::Flags::STATUS }
    }

    /// 遅延したフラグを作った EFLAGS: `prior` の決めないビットはそのまま、決めるビットは参照実行器の alu の値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `prior` の defines の外のビット (常に 1 のビット 1 も `prior` のまま。Wasm の式と同じく足さない) と、sake-cpu の alu (add・sub・logic、引数は幅に切る) の状態フラグの defines のビットを合わせた値 @test(lazy_flags_match_the_reference_alu)
    #[must_use]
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
    /// - 前: なし
    /// - 後: a、b、prior @test(simplify_is_equivalent_on_random_blocks)
    pub fn values(self) -> impl Iterator<Item = Value> {
        [self.a, self.b, self.prior].into_iter()
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 値の番号が表の外なら `None`
    /// - 後: 値 `value` の定義 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn node(&self, value: Value) -> Option<Node> {
        self.nodes.get(value.index()).copied()
    }

    /// 作用と statepoint が使う値 (ブロックの外から見える値)。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 値が前の値でない値を使うか、読み出しの値の作用が読み出しでないか、同じ作用の値が二つあれば `None`
    /// - 後: 各値が決まる時 (0 は入口、k + 1 は作用 k の後) @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn times(&self) -> Option<Vec<u32>> {
        let mut times: Vec<u32> = Vec::with_capacity(self.nodes.len());
        let mut loaded = alloc::vec![false; self.effects.len()];
        for (at, node) in self.nodes.iter().enumerate() {
            let before = |value: Value| (value.index() < at).then(|| times.get(value.index()).copied()).flatten();
            let time = match *node {
                Node::Const(_) | Node::Input(_) => 0,
                Node::Load(effect) => {
                    let k = usize::try_from(effect).ok()?;
                    let once = loaded.get_mut(k)?;
                    if *once || !matches!(self.effects.get(k), Some(Effect::Load { .. })) {
                        return None;
                    }
                    *once = true;
                    effect.checked_add(1)?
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
    /// - 前: なし
    /// - 拒む: times と同じ
    /// - 後: 値の番号を決まる時の順 (同じ時なら番号の順) に並べたものと、その時 @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn schedule(&self) -> Option<(Vec<usize>, Vec<u32>)> {
        let times = self.times()?;
        let mut order: Vec<usize> = (0..self.nodes.len()).collect();
        order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
        Some((order, times))
    }

    /// 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は作用 k より前に決まる値
    /// だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の書き込みは範囲の最後に
    /// 一つまでで、statepoint はその命令までに決まる値だけを使う。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 値の番号の約束が成り立つか: どの値も前の値だけを使い、作用 k は時 k までに決まる値だけを使い、命令の作用の範囲は順に並んで全ての作用を覆い、命令の書き込みは範囲の最後に一つまでで、statepoint はその命令の範囲の終わりまでに決まる値だけを使う @test(malformed_blocks_are_refused)
    #[must_use]
    pub fn well_formed(&self) -> bool {
        let Some(times) = self.times() else { return false };
        let time = |value: Value| times.get(value.index()).copied();
        let effects_ok = self.effects.iter().enumerate().all(|(k, effect)| {
            let k = u32::try_from(k).unwrap_or(u32::MAX);
            effect.operands().all(|value| time(value).is_some_and(|t| t <= k))
        });
        let mut expected = 0u32;
        for step in &self.steps {
            if step.first != expected || step.end < step.first {
                return false;
            }
            let range = usize::try_from(step.first).ok().zip(usize::try_from(step.end).ok());
            let Some(effects) = range.and_then(|(first, end)| self.effects.get(first..end)) else { return false };
            let stores = effects.iter().filter(|effect| matches!(effect, Effect::Store { .. })).count();
            let last_store = matches!(effects.last(), Some(Effect::Store { .. }));
            if stores > 1 || (stores == 1 && !last_store) {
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
    /// - 前: なし
    /// - 後: 番地と、書き込みなら書く値 @test(simplify_is_equivalent_on_random_blocks)
    pub fn operands(self) -> impl Iterator<Item = Value> {
        let (first, value) = match self {
            Effect::Load { addr, width: _ } => (addr, None),
            Effect::Store { addr, value, width: _ } => (addr, Some(value)),
            Effect::Trap { when, trap: _ } => (when, None),
        };
        core::iter::once(first).chain(value)
    }

    /// メモリのアクセスの番地と幅 (例外は `None`)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 例外の作用なら `None`
    /// - 後: 読み出しと書き込みの番地と幅 @test(lifted_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub const fn access(self) -> Option<(Value, Width)> {
        match self {
            Effect::Load { width, addr } | Effect::Store { width, addr, value: _ } => Some((addr, width)),
            Effect::Trap { when: _, trap: _ } => None,
        }
    }
}

impl State {
    /// 使う値 (レジスタ、EFLAGS、EIP の順)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: レジスタ (Reg::ALL の順)、EFLAGS、EIP の値 @test(simplify_is_equivalent_on_random_blocks)
    pub fn values(self) -> impl Iterator<Item = Value> {
        self.regs.into_iter().chain([self.flags, self.eip])
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 全ての値を `map` で (values と同じ順に) 置き換えた状態 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { regs: self.regs.map(&mut map), flags: map(self.flags), eip: map(self.eip) }
    }
}

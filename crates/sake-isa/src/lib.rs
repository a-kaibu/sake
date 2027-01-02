//! sake-isa: CPU の種類に依らない語彙。
//!
//! 命令の意味を持つ crate (32 ビットの x86 の sake-cpu、CPU ごとの他の crate) と、メモリを貸す側が共に使う
//! 型だけを置く。番地の幅は型の引数で、CPU の種類ごとに一つに決まる。命令・レジスタ・CPU の例外は CPU ごとに
//! 違うので、ここには置かない。
#![no_std]

// Flux の標準ライブラリの篩型。全ての製品の crate が読む。
#[cfg(flux)]
extern crate flux_core;

use core::fmt::Debug;
use core::hash::Hash;

/// 64 ビットの CPU のゲストの番地。
///
/// 値 (レジスタの中身) の `u64` と混ぜると型が合わない:
///
/// ```compile_fail,E0308
/// let at: sake_isa::Addr64 = 0x1000_u64;
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Addr64(u64);

impl Addr64 {
    /// # 契約
    /// - 後: 値 `value` の番地 @test(an_address_wraps_at_the_end_of_the_space)
    #[must_use]
    pub const fn new(value: u64) -> Addr64 {
        Addr64(value)
    }

    /// # 契約
    /// - 後: 番地の値 @test(an_address_wraps_at_the_end_of_the_space)
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// `offset` バイト先の番地。
    ///
    /// # 契約
    /// - 後: 番地 + `offset` (2^64 で回る) @test(an_address_wraps_at_the_end_of_the_space)
    #[must_use]
    pub const fn wrapping_add(self, offset: u64) -> Addr64 {
        Addr64(self.0.wrapping_add(offset))
    }
}

/// 整数を符号つきと見るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// 符号つき。
    Signed,
    /// 符号なし。
    Unsigned,
}

impl Sign {
    /// 命令の、符号なしを表す欄 (arm64 の U) の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば符号なし @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn from_unsigned_bit(set: bool) -> Self {
        if set { Self::Unsigned } else { Self::Signed }
    }

    /// 逆の見方。
    ///
    /// # 契約
    /// - 後: 符号つきなら符号なし、符号なしなら符号つき @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Signed => Self::Unsigned,
            Self::Unsigned => Self::Signed,
        }
    }

    /// 符号つきか。
    ///
    /// # 契約
    /// - 後: [`Sign::Signed`] だけが `true` @test(an_unsigned_bit_names_the_sign)
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(self, Self::Signed)
    }
}

/// 整数に収まらない下の部分 (小数部や、右へずらして出るビット) の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fraction {
    /// 捨てる。
    Cut,
    /// 命令か制御レジスタの決めた向きに丸める。
    Rounded,
}

impl Fraction {
    /// 命令の、丸めるかを表す欄の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば丸める @test(a_rounding_bit_names_the_fraction)
    #[must_use]
    pub const fn rounded_if(set: bool) -> Self {
        if set { Self::Rounded } else { Self::Cut }
    }
}

/// 大小を比べる命令の、静かな NaN の扱い。信号を出す NaN はどちらでも無効な演算になる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuietNan {
    /// 例外を起こさず、順序が無いとだけ答える。
    Passes,
    /// 無効な演算にする。
    Raises,
}

impl QuietNan {
    /// 命令の、静かな NaN でも例外を起こすかを表す欄の読み方。
    ///
    /// # 契約
    /// - 後: 立っていれば無効な演算にする @test(a_signaling_bit_names_the_quiet_nan)
    #[must_use]
    pub const fn raises_if(set: bool) -> Self {
        if set { Self::Raises } else { Self::Passes }
    }

    /// 無効な演算にするか。
    ///
    /// # 契約
    /// - 後: [`QuietNan::Raises`] だけが `true` @test(a_signaling_bit_names_the_quiet_nan)
    #[must_use]
    pub const fn raises(self) -> bool {
        matches!(self, Self::Raises)
    }
}

/// 16 バイトのメモリの番地に求める揃い。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// 16 の倍数。違えば例外。
    Sixteen,
    /// どの番地でもよい。
    Any,
}

impl Alignment {
    /// 二項演算のメモリの元に求める揃い。読む大きさが 16 バイトのときだけ揃いが要る。
    ///
    /// # 契約
    /// - 後: 16 バイトは 16 の倍数、他はどの番地でもよい @test(only_whole_operands_need_alignment)
    #[must_use]
    pub const fn of_operand(bytes: u8) -> Self {
        if bytes == 16 { Self::Sixteen } else { Self::Any }
    }
}

/// メモリへのアクセスの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// 読み出し。
    Read,
    /// 書き込み。
    Write,
    /// 命令としての読み出し。
    Execute,
}

/// アクセスが失敗した理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// アドレスに内容が無い。
    NotPresent,
    /// 権限が無い。
    Protection,
    /// 見張りのページ (PAGE_GUARD) に触れた。見張りは一度で外れ、同じアクセスをやり直すと元の権限で通る。
    Guard,
}

/// 番地の型 `A` のメモリへのアクセスの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemFault<A = u32> {
    /// 失敗した最初のアドレス。
    pub addr: A,
    /// アクセスの種類。
    pub access: Access,
    /// 理由。
    pub cause: Cause,
}

impl<A> MemFault<A> {
    /// 読んで書き戻す命令が報せる形。CPU はこの命令の読み出しの失敗も、書き込みの失敗として報せる。
    ///
    /// # 契約
    /// - 後: 読み出しの失敗なら書き込みの失敗、他はそのまま @test(an_update_reports_its_reads_as_writes)
    #[must_use]
    pub fn of_update(self) -> MemFault<A> {
        match self.access {
            Access::Read => MemFault { access: Access::Write, ..self },
            Access::Write | Access::Execute => self,
        }
    }
}

/// ゲストのメモリへの明示的なアクセス。
///
/// どの操作も、範囲の全部が成功するか、何も変えずに失敗するかのどちらかでなければならない。
/// 範囲がアドレス空間の終わりをまたぐアクセスは失敗として返す。
///
/// 番地の型 `A` は CPU が決める (32 ビットの CPU は `u32`、64 ビットの CPU は [`Addr64`])。幅の違う CPU の実行器へ
/// メモリを渡すと型が合わない:
///
/// ```compile_fail,E0277
/// fn wide(bus: &mut impl sake_isa::Bus<sake_isa::Addr64>) { let _ = bus; }
/// fn narrow(bus: &mut impl sake_isa::Bus) { wide(bus); }
/// ```
pub trait Bus<A = u32> {
    /// `addr` から `out` の長さだけ読む。
    #[flux_rs::spec(fn(&mut Self, A, &mut [u8]) -> Result<(), MemFault<A>>)]
    fn load(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>>;
    /// `addr` から `out` の長さだけ、命令として読む。
    #[flux_rs::spec(fn(&mut Self, A, &mut [u8]) -> Result<(), MemFault<A>>)]
    fn fetch(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>>;
    /// `addr` から `data` を書く。
    #[flux_rs::spec(fn(&mut Self, A, &[u8]) -> Result<(), MemFault<A>>)]
    fn store(&mut self, addr: A, data: &[u8]) -> Result<(), MemFault<A>>;
}

/// 実行器から外 (API の呼び出し、スレッドの終わり) へ出る境界のアドレス範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate<A = u32> {
    /// 最初のアドレス。
    pub first: A,
    /// 最後のアドレス。
    pub last: A,
}

impl<A: Copy + Ord> Gate<A> {
    /// `addr` が範囲の中か。
    ///
    /// # 契約
    /// - 後: `first <= addr <= last` なら `true` @test(a_gate_holds_its_ends)
    #[must_use]
    pub fn contains(self, addr: A) -> bool {
        self.first <= addr && addr <= self.last
    }
}

/// 参照実行器の実行の結果。`X` は止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran<X> {
    /// 止まった理由。
    pub exit: X,
    /// 完了した命令の数。
    pub steps: u64,
}

/// 参照実行器で命令を実行できる、64 ビットの番地の CPU の状態。
pub trait Interpreted {
    /// 止まった理由。
    type Exit;

    /// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 後: 止まった理由と、完了した命令の数 (`budget` 以下) @test(runs_stop_at_their_limits)
    #[flux_rs::spec(fn(&mut Self, &mut B, u64) -> Ran<Self::Exit>)]
    fn interpret<B: Bus<Addr64>>(&mut self, bus: &mut B, budget: u64) -> Ran<Self::Exit>;
}

/// 番地の型: アドレス空間の端で回る。
pub trait Address: Copy + Debug + Default + Ord + Hash {
    /// `start` からこの番地までの距離 (アドレス空間の端で回る)。
    ///
    /// # 契約
    /// - 後: `start` に足すとこの番地になる、アドレス空間の大きさより小さい数 @test(a_distance_wraps_with_the_width_of_the_address)
    fn since(self, start: Self) -> u64;
    /// この番地から `distance` バイト先 (アドレス空間の端で回る)。
    ///
    /// # 契約
    /// - 後: この番地からの距離が `distance` (アドレス空間の大きさで割った余り) の番地 @test(a_distance_wraps_with_the_width_of_the_address)
    #[must_use]
    fn plus(self, distance: u64) -> Self;
}

impl Address for u32 {
    fn since(self, start: u32) -> u64 {
        u64::from(self.wrapping_sub(start))
    }

    fn plus(self, distance: u64) -> u32 {
        let [a, b, c, d, ..] = distance.to_le_bytes();
        self.wrapping_add(u32::from_le_bytes([a, b, c, d]))
    }
}

impl Address for Addr64 {
    fn since(self, start: Addr64) -> u64 {
        self.0.wrapping_sub(start.0)
    }

    fn plus(self, distance: u64) -> Addr64 {
        Addr64(self.0.wrapping_add(distance))
    }
}

#[cfg(test)]
mod tests;

/// 二つの被演算子。引く数と引かれる数など、順のあるものを取り違えないよう名前で渡す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operands<T> {
    /// 左の値 (引き算では引かれる数、結果を置く側)。
    pub a: T,
    /// 右の値 (引き算では引く数)。
    pub b: T,
}

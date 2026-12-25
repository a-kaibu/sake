//! sake-isa: CPU の種類に依らない語彙。
//!
//! 命令の意味を持つ crate (32 ビットの x86 の sake-cpu、CPU ごとの他の crate) と、メモリを貸す側が共に使う
//! 型だけを置く。番地の幅は型の引数で、CPU の種類ごとに一つに決まる。命令・レジスタ・CPU の例外は CPU ごとに
//! 違うので、ここには置かない。
#![no_std]

// Flux の標準ライブラリの篩型。全ての製品の crate が読む (sake-lint の flux-scope)。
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
    ///
    /// 篩型で絞らない: 番地は全てのビットの並びで、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(u64) -> Addr64)]
    pub const fn new(value: u64) -> Addr64 {
        Addr64(value)
    }

    /// # 契約
    /// - 後: 番地の値 @test(an_address_wraps_at_the_end_of_the_space)
    ///
    /// 篩型で絞らない: 番地は全てのビットの並びで、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(Addr64) -> u64)]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// `offset` バイト先の番地。
    ///
    /// # 契約
    /// - 後: 番地 + `offset` (2^64 で回る) @test(an_address_wraps_at_the_end_of_the_space)
    ///
    /// 篩型で絞らない: 番地は 2 の冪で回る算術の全てのビットの並びで、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(Addr64, u64) -> Addr64)]
    pub const fn wrapping_add(self, offset: u64) -> Addr64 {
        Addr64(self.0.wrapping_add(offset))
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
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも読めないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `out` が `addr` からの内容
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 実装は失敗の理由を控えてよく、`out` の中身は決めない。ゲストのメモリは変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, A, &mut [u8]) -> Result<(), MemFault<A>>)]
    fn load(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>>;
    /// `addr` から `out` の長さだけ、命令として読む。
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも命令として読めないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `out` が `addr` からの内容
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 実装は失敗の理由を控えてよく、`out` の中身は決めない。ゲストのメモリは変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
    #[flux_rs::spec(fn(&mut Self, A, &mut [u8]) -> Result<(), MemFault<A>>)]
    fn fetch(&mut self, addr: A, out: &mut [u8]) -> Result<(), MemFault<A>>;
    /// `addr` から `data` を書く。
    ///
    /// # 契約
    /// - 拒む: 範囲の一部でも書けないか、アドレス空間の終わりをまたげば、最初に失敗したアドレスと理由の `MemFault`
    /// - 後: `addr` からの内容が `data`
    /// - 変える: self
    /// - 失敗: 変えうる self — 実装は失敗の理由を控えてよい。ゲストのメモリは一バイトも変えない
    ///
    /// 篩型で絞らない: 切れ端の長さは呼ぶ側が決め、どの長さも受け付ける。番地は全ての値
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
    ///
    /// 篩型で絞らない: 番地は全ての値を受け付け、戻り値は真偽
    #[flux_rs::spec(fn(Self, A) -> bool)]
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
    /// - 変える: bus, self
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut B, u64) -> Ran<Self::Exit>)]
    fn interpret<B: Bus<Addr64>>(&mut self, bus: &mut B, budget: u64) -> Ran<Self::Exit>;
}

/// 番地の型: アドレス空間の端で回る。
pub trait Address: Copy + Debug + Default + Ord + Hash {
    /// `start` からこの番地までの距離 (アドレス空間の端で回る)。
    ///
    /// # 契約
    /// - 後: `start` に足すとこの番地になる、アドレス空間の大きさより小さい数 @test(a_distance_wraps_with_the_width_of_the_address)
    ///
    /// 篩型で絞らない: 上限は番地の幅で、型ごとに違う
    #[flux_rs::spec(fn(Self, Self) -> u64)]
    fn since(self, start: Self) -> u64;
    /// この番地から `distance` バイト先 (アドレス空間の端で回る)。
    ///
    /// # 契約
    /// - 後: この番地からの距離が `distance` (アドレス空間の大きさで割った余り) の番地 @test(a_distance_wraps_with_the_width_of_the_address)
    ///
    /// 篩型で絞らない: 距離はどの値でも (端で回る)
    #[flux_rs::spec(fn(Self, u64) -> Self)]
    #[must_use]
    fn plus(self, distance: u64) -> Self;
}

impl Address for u32 {
    ///
    /// 篩型で絞らない: 上限は番地の幅で、型ごとに違う
    #[flux_rs::spec(fn(Self, Self) -> u64)]
    fn since(self, start: u32) -> u64 {
        u64::from(self.wrapping_sub(start))
    }

    ///
    /// 篩型で絞らない: 距離はどの値でも (端で回る)
    #[flux_rs::spec(fn(Self, u64) -> Self)]
    fn plus(self, distance: u64) -> u32 {
        let [a, b, c, d, ..] = distance.to_le_bytes();
        self.wrapping_add(u32::from_le_bytes([a, b, c, d]))
    }
}

impl Address for Addr64 {
    ///
    /// 篩型で絞らない: 上限は番地の幅で、型ごとに違う
    #[flux_rs::spec(fn(Self, Self) -> u64)]
    fn since(self, start: Addr64) -> u64 {
        self.0.wrapping_sub(start.0)
    }

    ///
    /// 篩型で絞らない: 距離はどの値でも (端で回る)
    #[flux_rs::spec(fn(Self, u64) -> Self)]
    fn plus(self, distance: u64) -> Addr64 {
        Addr64(self.0.wrapping_add(distance))
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, Addr64, Address, Cause, Gate, MemFault};

    #[test]
    fn an_address_wraps_at_the_end_of_the_space() {
        assert_eq!(Addr64::new(u64::MAX).wrapping_add(3), Addr64::new(2));
        assert_eq!(Addr64::new(0xFFFF_FFFF).wrapping_add(1).get(), 0x1_0000_0000);
    }

    #[test]
    fn a_distance_wraps_with_the_width_of_the_address() {
        assert_eq!((3u32.since(1), 1u32.since(3)), (2, 0xFFFF_FFFE));
        assert_eq!((1u32.plus(0x1_0000_0002), u32::MAX.plus(2), Addr64::new(u64::MAX).plus(2)), (3, 1, Addr64::new(1)));
        assert_eq!((Addr64::new(3).since(Addr64::new(1)), Addr64::new(1).since(Addr64::new(3))), (2, u64::MAX - 1));
    }

    #[test]
    fn an_update_reports_its_reads_as_writes() {
        for (access, reported) in [(Access::Read, Access::Write), (Access::Write, Access::Write), (Access::Execute, Access::Execute)] {
            let fault = MemFault { addr: 7_u32, access, cause: Cause::Guard };
            assert_eq!(fault.of_update(), MemFault { access: reported, ..fault });
        }
    }

    #[test]
    fn a_gate_holds_its_ends() {
        let narrow = Gate { first: 0x10_u32, last: 0x1F };
        for (addr, inside) in [(0xF, false), (0x10, true), (0x1F, true), (0x20, false)] {
            assert_eq!(narrow.contains(addr), inside, "{addr:#x}");
        }
        let wide = Gate { first: Addr64::new(0x1_0000_0010), last: Addr64::new(0x1_0000_0010) };
        assert!(wide.contains(Addr64::new(0x1_0000_0010)));
        assert!(!wide.contains(Addr64::new(0x10)));
    }
}

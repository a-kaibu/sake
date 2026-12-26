//! 32 ビットのハンドルとモジュールの、16 ビットの番号。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

/// 0 と、`HWND_TOPMOST` (-1) のような負の小さい数が、番号ではなく特別な意味を持つ幅。
const SPECIAL: u16 = 0x100;
/// 付ける番号の間隔。
const STEP: u16 = 4;

/// 16 ビットと 32 ビットの、同じものを指す番号の対応。
pub trait Names {
    /// 32 ビットのハンドルの 16 ビットの番号。
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u16>)]
    fn narrow(&mut self, value: u32) -> Option<u16>;

    /// 16 ビットの番号の 32 ビットのハンドル。
    fn wide(&self, value: u16) -> u32;
}

/// ハンドルの対応の表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Handles {
    #[save(1)]
    wide: BTreeMap<u16, u32>,
    #[save(2)]
    narrow: BTreeMap<u32, u16>,
    /// 無くなったハンドルの番号。指していたハンドルを指したままで、付ける番号が他に無くなれば空ける。
    #[save(3, absent = BTreeSet::new())]
    retired: BTreeSet<u16>,
}

/// 二つの幅で同じ意味を持つ特別な値 `value` の 16 ビットの形。
///
/// # 契約
/// - 拒む: 0x100 以上で -0x100 より小さい (符号つきで見て) 値なら `None`
/// - 後: 下位 16 ビット @kani(special_values_survive_both_ways)
///
/// 篩型で絞らない: 値はどれでも (比べるだけ)
fn special(value: u32) -> Option<u16> {
    let small = i16::try_from(value.cast_signed()).ok()?;
    if small.unsigned_abs() < SPECIAL { Some(small.cast_unsigned()) } else { None }
}

/// 16 ビットの特別な値 `value` の 32 ビットの形。
///
/// # 契約
/// - 拒む: 0x100 以上 0xFF00 以下なら `None`
/// - 後: 符号を広げた値 @kani(special_values_survive_both_ways)
///
/// 篩型で絞らない: 値はどれでも (比べるだけ)
fn widened(value: u16) -> Option<u32> {
    let small = value.cast_signed();
    if small.unsigned_abs() < SPECIAL { Some(i32::from(small).cast_unsigned()) } else { None }
}

impl Handles {
    /// 無くなったハンドルの番号 `value` を空ける。
    ///
    /// # 契約
    /// - 後: 番号は何も指さず、次に付ける番号になれる。付けていない番号なら何もしない @test(a_forgotten_number_is_free_again)
    /// - 変える: self.wide, self.narrow, self.retired
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub fn forget(&mut self, value: u16) {
        if let Some(wide) = self.wide.remove(&value) {
            self.narrow.remove(&wide);
        }
        self.retired.remove(&value);
    }

    /// 無くなったハンドルの番号 `value` を、他に空きが無くなれば付けられる番号にする。それまでは無くなったハンドルを指したままで、
    /// 無くなったハンドルをもう一度渡したプログラムには、32 ビットの関数が無くなったハンドルとして答える。
    ///
    /// # 契約
    /// - 後: 番号の指すハンドルは変わらない。付けていない番号なら何もしない @test(a_retired_number_is_reused_last)
    /// - 変える: self.retired
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub fn retire(&mut self, value: u16) {
        if self.wide.contains_key(&value) {
            self.retired.insert(value);
        }
    }
}

impl Names for Handles {
    /// 特別な値はそのまま、初めてのハンドルには下位 16 ビットから上へ最初に空いている 4 の倍数を付ける。空きが無ければ、同じ順で最初の、
    /// 無くなったハンドルの番号を付ける。
    ///
    /// # 契約
    /// - 拒む: 付けられる番号が全て使われていれば `None`
    /// - 後: 同じハンドルには同じ番号、違うハンドルには違う番号。渡したハンドルの番号は無くなった番号でなくなる @test(every_handle_has_its_own_number) @test(a_retired_number_is_reused_last)
    /// - 変える: self.wide, self.narrow, self.retired
    /// - 失敗: 何も変えない @test(numbers_run_out)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u16>)]
    fn narrow(&mut self, value: u32) -> Option<u16> {
        if let Some(special) = special(value) {
            return Some(special);
        }
        if let Some(known) = self.narrow.get(&value).copied() {
            self.retired.remove(&known);
            return Some(known);
        }
        let [low, high, ..] = value.to_le_bytes();
        let near = u16::from_le_bytes([low, high]) & !(STEP.saturating_sub(1));
        let free = |number: &u16| widened(*number).is_none() && !self.wide.contains_key(number);
        let from_near = || (0..=u16::MAX / STEP).map(|step| near.wrapping_add(step.wrapping_mul(STEP)));
        let number = from_near().find(free).or_else(|| from_near().find(|number| self.retired.contains(number)))?;
        self.forget(number);
        self.wide.insert(number, value);
        self.narrow.insert(value, number);
        Some(number)
    }

    /// 付けていない番号は、その番号のままの値にする。ハンドルにそのような値は無いので、受け取った関数は無効なハンドルとして扱う。
    ///
    /// # 契約
    /// - 後: 特別な値は符号を広げた値、付けた番号はそのハンドル @test(every_handle_has_its_own_number)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    fn wide(&self, value: u16) -> u32 {
        widened(value).or_else(|| self.wide.get(&value).copied()).absent(Absent::NotFound, u32::from(value))
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

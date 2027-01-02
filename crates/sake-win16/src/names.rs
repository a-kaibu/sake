//! 32 ビットのハンドルとモジュールの、16 ビットの番号。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::message::{Popups, Submenu};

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
    wide: BTreeMap<u16, u32>,
    narrow: BTreeMap<u32, u16>,
    /// 無くなったハンドルの番号。指していたハンドルを指したままで、付ける番号が他に無くなれば空ける。
    retired: BTreeSet<u16>,
    /// 16 ビットの手続きへ知らせたサブメニューの、項目の位置。
    popups: BTreeMap<Submenu, u32>,
}

/// 二つの幅で同じ意味を持つ特別な値 `value` の 16 ビットの形。
///
/// # 契約
/// - 拒む: 0x100 以上で -0x100 より小さい (符号つきで見て) 値なら `None`
/// - 後: 下位 16 ビット @kani(special_values_survive_both_ways)
fn special(value: u32) -> Option<u16> {
    let small = i16::try_from(value.cast_signed()).ok()?;
    if small.unsigned_abs() < SPECIAL { Some(small.cast_unsigned()) } else { None }
}

/// 16 ビットの特別な値 `value` の 32 ビットの形。
///
/// # 契約
/// - 拒む: 0x100 以上 0xFF00 以下なら `None`
/// - 後: 符号を広げた値 @kani(special_values_survive_both_ways)
fn widened(value: u16) -> Option<u32> {
    let small = value.cast_signed();
    if small.unsigned_abs() < SPECIAL { Some(i32::from(small).cast_unsigned()) } else { None }
}

impl Handles {
    /// 無くなったハンドルの番号 `value` を空ける。
    ///
    /// # 契約
    /// - 後: 番号は何も指さず、次に付ける番号になれる。付けていない番号なら何もしない @test(a_forgotten_number_is_free_again)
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
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub fn retire(&mut self, value: u16) {
        if self.wide.contains_key(&value) {
            self.retired.insert(value);
        }
    }
}

impl Handles {
    /// `at` の項目が開くサブメニューが `popup` (32 ビットのハンドル) であることを覚える。
    ///
    /// # 契約
    /// - 後: `at` は `popup` を、`popup` は `at` の位置を指す。前にどちらかを指していた組は無くなる @test(a_popup_keeps_its_latest_place)
    #[flux_rs::spec(fn(&mut Self, Submenu, u32))]
    pub fn note_popup(&mut self, at: Submenu, popup: u32) {
        let old: Vec<Submenu> = self.popups.iter().filter(|(_, known)| **known == popup).map(|(at, _)| *at).collect();
        for place in old {
            self.popups.remove(&place);
        }
        self.popups.insert(at, popup);
    }
}

impl Popups for Handles {
    fn popup(&self, at: Submenu) -> Option<u32> {
        self.popups.get(&at).copied()
    }

    fn position(&self, popup: u32) -> Option<u16> {
        self.popups.iter().find(|(_, known)| **known == popup).map(|(at, _)| at.position)
    }
}

impl Names for Handles {
    /// 特別な値はそのまま、初めてのハンドルには下位 16 ビットから上へ最初に空いている 4 の倍数を付ける。空きが無ければ、同じ順で最初の、
    /// 無くなったハンドルの番号を付ける。
    ///
    /// # 契約
    /// - 拒む: 付けられる番号が全て使われていれば `None`
    /// - 後: 同じハンドルには同じ番号、違うハンドルには違う番号。渡したハンドルの番号は無くなった番号でなくなる @test(every_handle_has_its_own_number) @test(a_retired_number_is_reused_last)
    /// - 失敗: 何も変えない @test(numbers_run_out)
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
    fn wide(&self, value: u16) -> u32 {
        widened(value).or_else(|| self.wide.get(&value).copied()).absent(Absent::NotFound, u32::from(value))
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

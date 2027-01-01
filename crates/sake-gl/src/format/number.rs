//! 形式の番号と、番号の一覧。

use super::*;

/// 番号がどの一覧のものか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum List {
    /// GDI Generic の [`COUNT`] 個。
    Generic,
    /// ドライバーの形式の後ろに GDI Generic の形式が続く一覧。
    Driver,
}

impl List {
    /// ドライバーを使うかで選ぶ一覧。
    ///
    /// # 契約
    /// - 後: 使えば [`List::Driver`] @test(driver_numbers_follow_the_measured_list)
    #[must_use]
    pub const fn of(driver: bool) -> List {
        if driver { List::Driver } else { List::Generic }
    }

    /// 形式の数 (DescribePixelFormat の答え)。
    ///
    /// # 契約
    /// - 後: GDI Generic は 36、ドライバーは 612 @test(driver_numbers_follow_the_measured_list)
    #[must_use]
    pub const fn count(self) -> u32 {
        match self {
            List::Generic => COUNT,
            List::Driver => driver::COUNT.saturating_add(COUNT),
        }
    }
}

/// 形式の番号 (1 始まり、[`List::count`] まで)。範囲の外の番号は作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Number {
    value: u32,
    list: List,
}

impl Number {
    /// GDI Generic の 1 番。
    pub(super) const FIRST: Number = Number { value: 1, list: List::Generic };

    /// GDI Generic の番号 `value` の形式。
    ///
    /// # 契約
    /// - 拒む: 1 から [`COUNT`] でなければ `None`
    /// - 後: 番号が `value` @kani(gl_format_numbers)
    #[must_use]
    pub const fn new(value: u32) -> Option<Number> {
        Number::listed(List::Generic, value)
    }

    /// 一覧 `list` の番号 `value` の形式。
    ///
    /// # 契約
    /// - 拒む: 1 から [`List::count`] でなければ `None`
    /// - 後: 番号が `value` @test(driver_numbers_follow_the_measured_list)
    #[must_use]
    pub const fn listed(list: List, value: u32) -> Option<Number> {
        if value >= 1 && value <= list.count() { Some(Number { value, list }) } else { None }
    }

    /// 番号の値。
    ///
    /// # 契約
    /// - 後: 作ったときの値 @kani(gl_format_numbers)
    #[must_use]
    pub const fn get(self) -> u32 {
        self.value
    }

    /// GDI Generic の全ての番号を小さい順に。
    ///
    /// # 契約
    /// - 後: 1 から [`COUNT`] まで一度ずつ @test(the_table_is_the_measured_one)
    pub fn all() -> impl Iterator<Item = Number> {
        (1..=COUNT).filter_map(Number::new)
    }

    /// ドライバーの形式なら、その中身。GDI Generic の形式は `None`。
    pub(super) const fn driven(self) -> Option<driver::Entry> {
        match self.list {
            List::Generic => None,
            List::Driver => driver::Entry::new(self.value),
        }
    }

    /// この番号の形式で描けるか。ドライバーの複数の標本の形式と、8 ビットより深い色の形式は、面の中身を測っていない。
    ///
    /// # 契約
    /// - 後: 描けない形式は偽 @test(driver_numbers_follow_the_measured_list)
    #[must_use]
    pub const fn drawable(self) -> bool {
        match self.driven() {
            Some(entry) => entry.drawable(),
            None => true,
        }
    }

    /// PIXELFORMATDESCRIPTOR の 40 バイト。
    ///
    /// # 契約
    /// - 後: 測った一覧の値 @test(driver_numbers_follow_the_measured_list) @test(sake::guests gl2formats::the_default_host_matches_windows)
    #[must_use]
    pub const fn descriptor(self) -> [u8; DESCRIPTOR_LEN] {
        match self.driven() {
            Some(entry) => entry.descriptor(),
            None => self.generic().descriptor(),
        }
    }

    /// この番号の形式で描く面。
    ///
    /// # 契約
    /// - 後: GDI Generic の形式は表の `get` 番目、ドライバーの形式は色が 32 ビットの面 @test(driver_numbers_follow_the_measured_list) @kani(gl_format_numbers)
    #[must_use]
    pub const fn format(self) -> Format {
        match self.driven() {
            Some(entry) => entry.format(),
            None => self.generic(),
        }
    }

    /// GDI Generic の表の並び (色のビット数の大きい順、アルファ無し・有り・番号の順、32 ビットだけは一枚・二枚の順、奥行きの大きい順) の形式。
    /// ドライバーの一覧では、ドライバーの形式の後ろの番号がこの表の番号になる。
    const fn generic(self) -> Format {
        let first = match self.list {
            List::Generic => 1,
            List::Driver => driver::COUNT.saturating_add(1),
        };
        let at = self.value.saturating_sub(first);
        let depth = if at.is_multiple_of(2) { Depth::Bits32 } else { Depth::Bits16 };
        let (color, group, buffers) = match at {
            0..12 => (Color::Bits32, at / 4, if (at / 2).is_multiple_of(2) { Buffers::Single } else { Buffers::Double }),
            12..18 => (Color::Bits24, (at / 2) % 3, Buffers::Single),
            18..24 => (Color::Bits16, (at / 2) % 3, Buffers::Single),
            24..30 => (Color::Bits8, (at / 2) % 3, Buffers::Single),
            _ => (Color::Bits4, (at / 2) % 3, Buffers::Single),
        };
        let kind = match group {
            0 => Kind::Rgb,
            1 => Kind::Rgba,
            _ => Kind::Index,
        };
        Format { color, kind, buffers, depth, origin: Origin::Generic }
    }
}

//! 縦に粗い部品を持つ JPEG の、行の組と、行を飛ばして読むときに残る前の組。
//!
//! Windows の読み手は、縦に粗い部品の行をまとめて組にし、一組ずつ広げる。前後の行を見ずに広げる絵では、組の途中から
//! 行を飛ばすと、広げた前の組が残ることがあり、その行を答える (guest/wicskip.golden)。

use sake_num::AtLeastOne as _;
use sake_save::Save;

#[cfg(kani)]
mod proofs;

/// 一度に広げる行の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Groups {
    /// 一組の行の数。
    #[save(1)]
    pub(super) tall: u32,
    /// 読む単位の行の数。組の倍数。
    #[save(2)]
    pub(super) unit: u32,
}

/// 上から順に読む絵の、読んでいる所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Reading {
    /// 次の行。
    #[save(1)]
    next: u32,
    /// 広げてある組の、初めの行。
    #[save(2)]
    held: u32,
}

impl Reading {
    /// 次に読む行。
    ///
    /// # 契約
    /// - 後: 前に読んだ行の次の行 @kani(skipped_rows_are_above)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[must_use]
    pub const fn next(self) -> u32 {
        self.next
    }

    /// 組にしない絵の、`y` 行目を読み終えた所。
    ///
    /// # 契約
    /// - 後: 次の行は `y` の次 @kani(skipped_rows_are_above)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[must_use]
    pub const fn after(y: u32) -> Reading {
        Reading { next: y.wrapping_add(1), held: 0 }
    }
}

impl Groups {
    /// `reading` から `y` 行目を読むときに見える行と、読み終えた所。`y` が読んだ行なら初めから読み直す。
    ///
    /// # 契約
    /// - 後: 組の途中から単位の終わりより手前へ飛び、組の中の位置が下がらなければ、前の組の同じ位置の行。他は `y` 行目 @kani(skipped_rows_are_above) @test(skipped_rows_match_windows)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[must_use]
    pub fn read(self, reading: Reading, y: u32) -> (u32, Reading) {
        let at = if y < reading.next { Reading::default() } else { reading };
        let within = |row: u32, count: u32| row % count.at_least_one();
        let (inside, place) = (within(at.next, self.tall), within(y, self.tall));
        let top = y.wrapping_sub(place);
        // 単位の残りの行。
        let rest = within(self.unit.wrapping_sub(within(at.next, self.unit)), self.unit);
        let same = top == at.next.wrapping_sub(inside);
        let stays = inside > 0 && place >= inside && (same || y.wrapping_sub(at.next) < rest);
        let held = if stays { at.held } else { top };
        (held.wrapping_add(place), Reading { next: y.wrapping_add(1), held })
    }
}

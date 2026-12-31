//! 項目の画像の一覧が変える寸法。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::metrics::Metrics;

/// 画像の一覧の間の隙間 (名前の左端までの画素)。
const IMAGE_GAP: i32 = 3;
/// 測った画像の一覧の一辺の下限。
const LEAST_IMAGE: i32 = 8;

/// TVSIL_NORMAL の画像の一覧の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Images {
    /// 画像の一覧のハンドル。
    pub list: u32,
    /// 画像の幅。
    pub width: i32,
    /// 画像の高さ。
    pub height: i32,
}

/// 測っていない大きさの画像の一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnmeasuredImages;

/// 画像の一覧の画像の大きさの一語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeWord(pub u32);

/// 画像の一覧の画像の大きさを一語にする: 下の語が幅、上の語が高さ。無い一覧は 0。
///
/// # 契約
/// - 後: 65535 までの大きさは [`Images::unpacked`] で元に戻る @test(tests::images::a_size_word_keeps_both_sides)
#[must_use]
pub const fn packed(size: Option<[u32; 2]>) -> u32 {
    let Some([width, height]) = size else {
        return 0;
    };
    width.saturating_add(height.saturating_mul(0x1_0000))
}

impl Images {
    /// 一覧 `list` の寸法を [`packed`] の語から読む。
    ///
    /// # 契約
    /// - 後: 下の語が幅、上の語が高さ @test(tests::images::a_size_word_keeps_both_sides)
    #[must_use]
    pub fn unpacked(list: u32, SizeWord(word): SizeWord) -> Self {
        Self { list, width: i32::from(sake_num::low_half(word)), height: i32::from(sake_num::low_half(word >> 16)) }
    }

    /// 画像と隙間の幅。
    const fn slot(self) -> i32 {
        self.width.saturating_add(IMAGE_GAP)
    }
}

impl Metrics {
    /// 決めていない高さ: 書体の高さと画像の高さの大きい方。
    pub(super) const fn fit(&self) -> i32 {
        match self.images {
            // 奇数の画像の高さは偶数に切り上げる (guest/treefont.golden の 17 画素)。
            Some(found) if found.height.saturating_add(found.height & 1) > self.natural => found.height.saturating_add(found.height & 1),
            Some(_) | None => self.natural,
        }
    }

    /// 書体を替えた。`tall` は書体の tmHeight。項目の高さは 3 を足して偶数に切り下げた値と画像の高さの大きい方で、
    /// TVM_SETITEMHEIGHT で決めた高さは残る (guest/treefont.golden)。
    ///
    /// # 契約
    /// - 後: 高さは上の値 @test(tests::metrics_follow_the_font)
    pub const fn set_font(&mut self, tall: i32) {
        self.tall = tall;
        let natural = tall.saturating_add(3);
        self.natural = if self.odd_heights { natural } else { natural & !1 };
        if !self.fixed {
            self.height = self.fit();
        }
    }

    /// TVM_SETIMAGELIST (TVSIL_NORMAL)。一覧を付けると字下げは画像の幅と隙間まで、高さは画像の高さまで広がる。外すと高さは
    /// 既定に戻り、字下げは残る (guest/treeimage.golden)。
    ///
    /// # 契約
    /// - 拒む: 8 画素より小さいか奇数の高さの画像は [`UnmeasuredImages`]
    /// - 後: 前の一覧のハンドル @test(tests::images::a_list_widens_the_rows)
    pub fn set_images(&mut self, images: Option<Images>) -> Result<u32, UnmeasuredImages> {
        if images.is_some_and(|found| found.width < LEAST_IMAGE || found.height < LEAST_IMAGE || (found.height & 1 != 0 && !self.odd_heights)) {
            return Err(UnmeasuredImages);
        }
        let old = self.images.map(|found| found.list).absent(Absent::Unset, 0);
        self.images = images;
        // 字下げは画像の幅と隙間が超えるときだけ広がり、そのときは書体の高さに 2 を足した値も下回らない (guest/treefont.golden)。
        let slot = images.map(Images::slot).absent(Absent::Unset, 0);
        if slot > self.indent {
            self.indent = slot.max(self.tall.saturating_add(2));
        }
        if !self.fixed {
            self.height = self.fit();
        }
        Ok(old)
    }

    /// 名前の左に画像と隙間が取る幅 (一覧が無ければ 0)。
    ///
    /// # 契約
    /// - 後: 画像の幅と隙間の和 @test(tests::images::a_list_widens_the_rows)
    #[must_use]
    pub fn image_slot(&self) -> i32 {
        self.images.map(Images::slot).absent(Absent::Unset, 0)
    }
}

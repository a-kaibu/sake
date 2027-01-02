//! 画像の並びの帯の中の枠の位置と、持てる数。

use sake_num::{Absent, OrAbsent};
use std::num::TryFromIntError;
use sake_raster::geom::{Point, Size};

/// 最初の並びのハンドル。
pub const FIRST_LIST: u32 = 0x00E0_0008;

/// 並びのハンドルの間。
pub const LIST_STEP: u32 = 8;

/// 帯に横に並ぶ画像の数。
pub const COLUMNS: u32 = 4;

/// 帯の中の `index` 番目の画像の枠 (左・上・右・下)。
///
/// # 契約
/// - 後: 横に 4 枚ずつ並ぶ帯の枠 (あふれは飽和) @kani(imagelist_cell) @test(sake::guests imagelist::the_default_host_matches_windows)
#[must_use]
pub const fn cell(index: u32, Size { width, height }: Size<u32>) -> [u32; 4] {
    let left = (index % COLUMNS).saturating_mul(width);
    let top = (index / COLUMNS).saturating_mul(height);
    [left, top, left.saturating_add(width), top.saturating_add(height)]
}

/// 最も大きいハンドルが `last` のときの、次の並びのハンドル。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 並びが無ければ [`FIRST_LIST`]、他は `last` に [`LIST_STEP`] を足した、NULL でも今のどのハンドルでもない値 @kani(imagelist_handles)
#[must_use]
pub fn next_list(last: Option<u32>) -> Option<u32> {
    last.map(|last| last.checked_add(LIST_STEP)).absent(Absent::Unset, Some(FIRST_LIST))
}

/// 画像 `index` の枠の左上から写す位置と大きさ。
///
/// # 契約
/// - 後: 枠の左上と幅と高さ (符号のある範囲で切る) @kani(imagelist_places) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub fn frame(index: u32, size: [u32; 2]) -> (Point<i32>, Size<i32>) {
    let near = |value: u32| value.min(i32::MAX.cast_unsigned()).cast_signed();
    let [left, top, _, _] = cell(index, size.into());
    (Point { x: near(left), y: near(top) }, Size { width: near(size[0]), height: near(size[1]) })
}

/// 大きさ `size` の画像 `cells` 枚の枠を、横に 4 枚ずつ並べる帯の幅と高さ。
///
/// # 契約
/// - 後: 全ての枠 ([`frame`]) が入る最も低い帯 (あふれは飽和) @kani(imagelist_expanse) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn expanse(Size { width, height }: Size<u32>, cells: u32) -> (u32, u32) {
    (width.saturating_mul(COLUMNS), height.saturating_mul(cells.div_ceil(COLUMNS)))
}

/// 画像を足す帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adding {
    /// 帯が今持てる数。
    pub capacity: u32,
    /// 今の画像の数。
    pub count: u32,
    /// 足す数。
    pub more: u32,
    /// 伸ばすときに増やす数。
    pub grow: u32,
}

/// 画像を足した後の、帯が持てる数。
///
/// # 契約
/// - 後: 足りれば今の `capacity`、足りなければ `grow` と `more` の大きい方と 1 を足した数 @kani(imagelist_room) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn room(Adding { capacity, count, more, grow }: Adding) -> u32 {
    let need = count.saturating_add(more);
    if need <= capacity { capacity } else { capacity.saturating_add(if more > grow { more } else { grow }).saturating_add(1) }
}

/// 帯の持てる数の始めと増やし方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    /// 始めの数。
    pub initial: u32,
    /// 伸ばすときに増やす数。
    pub grow: u32,
}

/// ImageList_Create の始めの数と増やす数から、帯が持てる数と、伸ばすときに増やす数。
///
/// # 契約
/// - 後: 始めの数は負なら 0、増やす数は 4 より小さければ (負も) 4、他は 4 の倍数へ切り上げる @kani(imagelist_room) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn capacities(Capacity { initial, grow }: Capacity) -> Capacity {
    let initial = if initial.cast_signed() < 0 { 0 } else { initial };
    let grow = if grow.cast_signed() < 4 { 4 } else { grow.div_ceil(4).saturating_mul(4) };
    Capacity { initial, grow }
}

/// ImageList_Read の見出しの持てる数と増やす数から、読んだ並びの帯が持てる数と増やす数。
///
/// # 契約
/// - 後: 持てる数は見出しより一つ少ない (作った並びが帯に空けておく一つ)、増やす数は作るときと同じ丸め @test(sake::guests imagegrow::the_default_host_matches_windows)
#[must_use]
pub const fn read_capacities(Capacity { initial: held, grow }: Capacity) -> Capacity {
    let Capacity { grow, .. } = capacities(Capacity { initial: 0, grow });
    Capacity { initial: held.saturating_sub(1), grow }
}

/// 作業用のビットマップの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bench(pub Size<i32>);

impl Bench {
    /// 大きさ `size` が入らず、作り直すときの新しい大きさ。
    ///
    /// # 契約
    /// - 拒む: 幅も高さも今の大きさ以下なら `None` (作り直さない)
    /// - 後: 他は `size` そのもの (前の大きさは囲まない) @kani(imagelist_bench_grown) @test(sake::guests imagework::the_default_host_matches_windows) @test(sake::guests imagestale::the_default_host_matches_windows)
    #[must_use]
    pub const fn grown(self, size: Size<i32>) -> Option<Size<i32>> {
        if size.width > self.0.width || size.height > self.0.height { Some(size) } else { None }
    }
}

/// 帯の中の位置 `at` から始まる大きさ `size` の矩形の、帯の大きさ `strip` に入る部分の大きさ。
///
/// # 契約
/// - 後: 幅と高さは 0 以上、頼まれた大きさ以下で、帯の右と下を超えない (頼まれた大きさが負なら 0) @kani(imagelist_inside) @test(sake::guests imageramp::the_default_host_matches_windows)
#[must_use]
pub fn inside(at: Point<i32>, size: Size<i32>, strip: Size<u32>) -> Size<i32> {
    let left = |at: i32, length: i32, limit: u32| length.min(limit.saturating_sub_signed(at).min(i32::MAX.cast_unsigned()).cast_signed()).max(0);
    Size { width: left(at.x, size.width, strip.width), height: left(at.y, size.height, strip.height) }
}

/// 帯の大きさ `strip` に、位置 `at` から大きさ `size` の矩形の右と下が入るか。
///
/// # 契約
/// - 後: 左 + 幅が帯の幅以下で、上 + 高さが帯の高さ以下なら真 (負の位置はそのまま足す) @test(sake-comctl32-core::layout tests::a_rectangle_fits_when_its_far_edges_are_on_the_strip)
#[must_use]
pub fn holds(at: Point<i32>, size: Size<i32>, strip: Size<u32>) -> bool {
    let within = |at: i32, length: i32, limit: u32| i64::from(at).saturating_add(i64::from(length)) <= i64::from(limit);
    within(at.x, size.width, strip.width) && within(at.y, size.height, strip.height)
}

/// 足すビットマップの幅と、画像の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut {
    /// ビットマップの幅。
    pub width: u32,
    /// 画像一枚の幅。
    pub each: u32,
}

impl Cut {
    /// 横に切って取れる画像の数。
    ///
    /// # 契約
    /// - 後: 画像の幅の枚数分がビットマップの幅を超えない最も大きい数。画像の幅が 0 なら 0 @test(sake-comctl32-core::layout tests::cut_pictures_fit_in_the_bitmap)
    #[must_use]
    pub fn pictures(self) -> u32 {
        self.width.checked_div(self.each).absent(Absent::DividedByZero, 0)
    }

    /// `step` 枚目の画像の、ビットマップの中の左端。
    ///
    /// # 契約
    /// - 後: 画像の幅の `step` 倍 (符号のある範囲で飽和) @test(sake-comctl32-core::layout tests::cut_pictures_fit_in_the_bitmap)
    #[must_use]
    pub fn left(self, step: u32) -> i32 {
        match i32::try_from(u64::from(self.each).saturating_mul(u64::from(step))) {
            Ok(left) => left,
            Err(TryFromIntError { .. }) => i32::MAX,
        }
    }
}

/// 大きさ `size` の面の画素の数。
///
/// # 契約
/// - 後: 幅と高さの積 (32 ビットで飽和) @test(sake-comctl32-core::layout tests::an_area_counts_every_pixel)
#[must_use]
pub const fn area(Size { width, height }: Size<u32>) -> u32 {
    width.saturating_mul(height)
}

/// 並びの画像の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Images(pub u32);

impl Images {
    /// `more` 枚を足した数。
    ///
    /// # 契約
    /// - 後: 和 (32 ビットで飽和) @test(sake-comctl32-core::layout tests::added_images_are_counted)
    #[must_use]
    pub const fn after(self, more: u32) -> u32 {
        self.0.saturating_add(more)
    }

    /// 番号 `index` の求める枠。
    ///
    /// # 契約
    /// - 拒む: -1 でなく数の外の番号なら `None`
    /// - 後: -1 なら終わりの次の枠、他は `index` @kani(imagelist_slots) @test(sake::guests iconlist::the_default_host_matches_windows)
    #[must_use]
    pub const fn slot(self, index: u32) -> Option<u32> {
        let Images(count) = self;
        if index == u32::MAX {
            Some(count)
        } else if index < count {
            Some(index)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;

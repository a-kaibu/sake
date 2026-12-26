//! 画像の並びの帯の中の枠の位置と、持てる数。

use sake_num::{Absent, OrAbsent};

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
///
/// 篩型で絞らない: 番号はどの値でも (掛けて足すだけ)
#[must_use]
pub const fn cell(index: u32, [width, height]: [u32; 2]) -> [u32; 4] {
    let left = (index % COLUMNS).saturating_mul(width);
    let top = (index / COLUMNS).saturating_mul(height);
    [left, top, left.saturating_add(width), top.saturating_add(height)]
}

/// 最も大きいハンドルが `last` のときの、次の並びのハンドル。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 並びが無ければ [`FIRST_LIST`]、他は `last` に [`LIST_STEP`] を足した、NULL でも今のどのハンドルでもない値 @kani(imagelist_handles)
///
/// 篩型で絞らない: ハンドルはどの値でも (あふれは断る)
#[must_use]
pub fn next_list(last: Option<u32>) -> Option<u32> {
    last.map(|last| last.checked_add(LIST_STEP)).absent(Absent::Unset, Some(FIRST_LIST))
}

/// 画像 `index` の枠の左上から写す位置と大きさ。
///
/// # 契約
/// - 後: 枠の左上と幅と高さ (符号のある範囲で切る) @kani(imagelist_places) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (掛けて足すだけ)
#[must_use]
pub fn frame(index: u32, size: [u32; 2]) -> ((i32, i32), (i32, i32)) {
    let near = |value: u32| value.min(i32::MAX.cast_unsigned()).cast_signed();
    let [left, top, _, _] = cell(index, size);
    ((near(left), near(top)), (near(size[0]), near(size[1])))
}

/// 大きさ `size` の画像 `cells` 枚の枠を、横に 4 枚ずつ並べる帯の幅と高さ。
///
/// # 契約
/// - 後: 全ての枠 ([`frame`]) が入る最も低い帯 (あふれは飽和) @kani(imagelist_expanse) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (あふれは飽和)
#[must_use]
pub const fn expanse([width, height]: [u32; 2], cells: u32) -> (u32, u32) {
    (width.saturating_mul(COLUMNS), height.saturating_mul(cells.div_ceil(COLUMNS)))
}

/// 画像 `count` 枚に `more` 枚を足すときの、帯が持てる数。
///
/// # 契約
/// - 後: 足りれば今の `capacity`、足りなければ `grow` と `more` の大きい方と 1 を足した数 @kani(imagelist_room) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (あふれは飽和)
#[must_use]
pub const fn room(capacity: u32, count: u32, more: u32, grow: u32) -> u32 {
    let need = count.saturating_add(more);
    if need <= capacity { capacity } else { capacity.saturating_add(if more > grow { more } else { grow }).saturating_add(1) }
}

/// ImageList_Create の始めの数と増やす数から、帯が持てる数と、伸ばすときに増やす数。
///
/// # 契約
/// - 後: 始めの数は負なら 0、増やす数は 4 より小さければ (負も) 4、他は 4 の倍数へ切り上げる @kani(imagelist_room) @test(sake::guests imageops::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (切り上げは飽和)
#[must_use]
pub const fn capacities(initial: u32, grow: u32) -> (u32, u32) {
    let initial = if initial.cast_signed() < 0 { 0 } else { initial };
    let grow = if grow.cast_signed() < 4 { 4 } else { grow.div_ceil(4).saturating_mul(4) };
    (initial, grow)
}

/// 大きさ `bench` の作業用のビットマップに大きさ `size` が入らず、作り直すときの新しい大きさ。
///
/// # 契約
/// - 拒む: 幅も高さも `bench` 以下なら `None` (作り直さない)
/// - 後: 他は `size` そのもの (前の大きさは囲まない) @kani(imagelist_bench_grown) @test(sake::guests imagework::the_default_host_matches_windows) @test(sake::guests imagestale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn bench_grown(bench: (i32, i32), size: (i32, i32)) -> Option<(i32, i32)> {
    if size.0 > bench.0 || size.1 > bench.1 { Some(size) } else { None }
}

/// 帯の中の位置 `at` から始まる大きさ `size` の矩形の、帯の大きさ `strip` に入る部分の大きさ。
///
/// # 契約
/// - 後: 幅と高さは 0 以上、頼まれた大きさ以下で、帯の右と下を超えない (頼まれた大きさが負なら 0) @kani(imagelist_inside) @test(sake::guests imageramp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (切り詰めるだけ)
#[must_use]
pub fn inside(at: (i32, i32), size: (i32, i32), strip: (u32, u32)) -> (i32, i32) {
    let left = |at: i32, length: i32, limit: u32| length.min(limit.saturating_sub_signed(at).min(i32::MAX.cast_unsigned()).cast_signed()).max(0);
    (left(at.0, size.0, strip.0), left(at.1, size.1, strip.1))
}

/// 画像 `count` 枚の並びの、番号 `index` の求める枠。
///
/// # 契約
/// - 拒む: -1 でなく数の外の番号なら `None`
/// - 後: -1 なら終わりの次の枠、他は `index` @kani(imagelist_slots) @test(sake::guests iconlist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
#[must_use]
pub const fn slot(index: u32, count: u32) -> Option<u32> {
    if index == u32::MAX {
        Some(count)
    } else if index < count {
        Some(index)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

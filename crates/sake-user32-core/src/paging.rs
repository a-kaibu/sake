//! ゲストの番地を読み書きする長さの計算。

#[cfg(test)]
mod tests;

/// ページの大きさ (バイト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page(pub u32);

/// ゲスト (x86) のページ。
pub const GUEST_PAGE: Page = Page(0x1000);

/// 番地の起点と、その中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Within {
    /// 起点の番地。
    pub base: u32,
    /// 位置 (バイト)。
    pub at: u32,
}

/// 起点から位置だけ進んだ番地。
///
/// # 契約
/// - 後: 和 (32 ビットで回る) @test(runs_stay_inside_a_page)
#[must_use]
pub const fn address(Within { base, at }: Within) -> u32 {
    base.wrapping_add(at)
}

/// 番地 `next` から、大きさ `page` のページの終わりまでのバイト数。
///
/// # 契約
/// - 後: 1 以上 `page` 以下で、`next` に足すと次の境 (`page` が 0 なら 0) @test(runs_stay_inside_a_page)
#[must_use]
pub const fn to_page_end(next: u32, Page(page): Page) -> u32 {
    match next.checked_rem(page) {
        Some(past) => page.saturating_sub(past),
        None => 0,
    }
}

/// `base` からの `size` バイトのうち、まだの先頭 `at` の番地から、ページを越えずに続けて扱う番地と長さ。
///
/// # 契約
/// - 後: 番地は `base` に `at` を足したもの、長さはページの終わりと `size` の終わりの近い方まで @test(runs_stay_inside_a_page)
#[must_use]
pub const fn run(within: Within, size: u32, page: Page) -> (u32, u32) {
    let start = address(within);
    let room = to_page_end(start, page);
    let left = size.saturating_sub(within.at);
    (start, if room < left { room } else { left })
}

/// 長さ `len` の後に、1 字が `unit` バイトの `room` 字の欄を足した長さ。
///
/// # 契約
/// - 後: `len` に `room * unit` を足したもの (端で止まる) @test(fields_extend_by_their_room)
#[must_use]
pub const fn field_end(len: usize, Field { room, unit }: Field) -> usize {
    len.saturating_add(room.saturating_mul(unit))
}

/// 文字の欄の字数と、1 字のバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 字数。
    pub room: usize,
    /// 1 字のバイト数。
    pub unit: usize,
}

/// 32 ビットの語 `count` 個のバイト数。
///
/// # 契約
/// - 後: `count` の 4 倍 (端で止まる) @test(fields_extend_by_their_room)
#[must_use]
pub const fn word_bytes(count: usize) -> usize {
    count.saturating_mul(4)
}

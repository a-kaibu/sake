//! バッファとファイルの間で運ぶ量の計算。

use super::*;

/// 入れ物の番地と大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// 番地。
    pub buffer: u32,
    /// バイト数。
    pub size: u32,
}

/// 入れ物を伸ばす指定の量と、足りない数。
#[derive(Clone, Copy, Debug)]
pub struct Growth {
    /// 伸ばす指定 (adwInfo の一つ目)。
    pub step: u32,
    /// 足りない数。
    pub short: u32,
}

/// `count` バイトの読み書きで、`done` バイトまで済んだ進み。
#[derive(Clone, Copy, Debug)]
pub struct Transfer {
    /// 頼まれた数。
    pub count: u32,
    /// 済んだ数。
    pub done: u32,
}

impl Transfer {
    /// 残りの数。
    ///
    /// # 契約
    /// - 後: 頼まれた数から済んだ数を引いたもの (0 より小さくならない) @test(a_transfer_counts_down)
    #[must_use]
    pub const fn left(self) -> u32 {
        self.count.saturating_sub(self.done)
    }

    /// 手元の `room` バイトで今回写す数。
    ///
    /// # 契約
    /// - 後: 残りと `room` の小さい方 @test(a_transfer_counts_down)
    #[must_use]
    pub fn part(self, room: u32) -> u32 {
        self.left().min(room)
    }

    /// `part` バイトを写した後。
    ///
    /// # 契約
    /// - 後: 済んだ数が増える @test(a_transfer_counts_down)
    #[must_use]
    pub const fn step(self, part: u32) -> Transfer {
        Transfer { count: self.count, done: self.done.saturating_add(part) }
    }

    /// 残りを `room` バイトで写すのに足りない数。
    ///
    /// # 契約
    /// - 後: 頼まれた数が `room` を越える分 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn short(self, room: u32) -> u32 {
        self.count.saturating_sub(room)
    }

    /// ゲストの番地 `base` の、済んだ所の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn at(self, base: u32) -> u32 {
        base.wrapping_add(self.done)
    }

    /// 済んだ数と、直に `got` バイト写した数の和。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(a_transfer_counts_down)
    #[must_use]
    pub const fn with(self, got: u32) -> u32 {
        self.done.wrapping_add(got)
    }
}

/// ファイルの終わりの位置。
#[derive(Clone, Copy, Debug)]
pub struct Ending(pub u32);

/// 動く量。
#[derive(Clone, Copy, Debug)]
pub struct Distance(pub u32);

impl Ending {
    /// 終わりから `distance` 戻った位置。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る差 @test(seeking_moves_around_the_word)
    #[must_use]
    pub const fn back(self, distance: Distance) -> u32 {
        self.0.wrapping_sub(distance.0)
    }
}

impl Distance {
    /// 位置 `from` から進んだ位置。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る和 @test(seeking_moves_around_the_word)
    #[must_use]
    pub const fn past(self, from: &File) -> u32 {
        from.position().wrapping_add(self.0)
    }
}

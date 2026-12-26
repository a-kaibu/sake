//! HGLOBAL の上の流れの位置と大きさの計算。Windows 実機との照合は guest/olestream.c の縦断試験。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 流れの位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 先頭からの位置。終わりより先もある。
    pub at: u32,
    /// 流れの大きさ。
    pub size: u32,
}

/// 流れの中身のブロックの、今の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// ゲストの番地。
    pub start: u32,
    /// ブロックの大きさ。
    pub size: u32,
}

impl Place {
    /// `count` バイトを頼まれて読めるバイト数。
    ///
    /// # 契約
    /// - 後: 位置から終わりまでと `count` の小さい方。終わりから先なら 0 @kani(ole_stream_places) @test(sake::guests olestream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, u32[@count]) -> u32{n: n <= count})]
    #[must_use]
    pub const fn readable(self, count: u32) -> u32 {
        let left = self.size.saturating_sub(self.at);
        if left < count { left } else { count }
    }

    /// `len` バイトを読み書きした後の位置。
    ///
    /// # 契約
    /// - 拒む: 2^32 以上になれば `None`
    /// - 後: 位置に `len` を足した値 @test(moving_is_adding) @test(sake::guests olestream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 長さはどの値でも (越えれば拒む)
    #[must_use]
    pub const fn after(self, len: u32) -> Option<u32> {
        self.at.checked_add(len)
    }

    /// 起点 `origin` (0 は先頭、1 は今の位置、2 は終わり) から `by` だけ動かした位置。
    ///
    /// 移動量の上の語は見ない。先頭からは 2^31 未満だけ、他は符号付きの移動量で、2^32 を越えるか 0 を下回れば動けない。
    ///
    /// # 契約
    /// - 拒む: 動けない位置と、知らない起点は `None` (STG_E_SEEKERROR)
    /// - 後: 動いた後の位置 @kani(ole_stream_places) @test(sake::guests olestream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの引数はどの値でも (動けなければ `None`)
    #[must_use]
    pub const fn moved(self, origin: Origin, by: i32) -> Option<u32> {
        match origin.0 {
            0 => 0u32.checked_add_signed(by),
            1 => self.at.checked_add_signed(by),
            2 => self.size.checked_add_signed(by),
            3.. => None,
        }
    }

    /// 流れの位置の、ブロック `block` の中のゲストの番地。
    ///
    /// # 契約
    /// - 拒む: ブロックが流れより小さければ `None` (Windows はブロックの外を読み書きする)
    /// - 後: ブロックの始まりに位置を足した番地 @test(a_place_is_inside_its_block) @test(sake::guests olestream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[must_use]
    pub const fn inside(self, block: Block) -> Option<u32> {
        if block.size < self.size { None } else { Some(block.start.wrapping_add(self.at)) }
    }
}

/// STREAM_SEEK の起点の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin(pub u32);

impl Origin {
    /// 今の位置から動かすか (他の起点は位置を見ない)。
    ///
    /// # 契約
    /// - 後: STREAM_SEEK_CUR なら真 @test(only_the_current_origin_looks_at_the_place)
    #[must_use]
    pub const fn from_here(self) -> bool {
        self.0 == 1
    }
}

/// 大きさ `size` の流れのブロックのバイト数。
///
/// # 契約
/// - 後: `size`。0 なら 1 @kani(ole_stream_blocks) @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32[@size]) -> u32{n: n >= 1 && n >= size})]
#[must_use]
pub const fn block_bytes(size: u32) -> u32 {
    if size == 0 { 1 } else { size }
}

//! SPI_GETNONCLIENTMETRICS が受ける cbSize (Windows 実機 guest/spi.golden・spiw.golden)。
//!
//! 今の構造の大きさと、末尾の iPaddedBorderWidth (4 バイト) の無い大きさを受ける。0 と 100 は何も書かずに断り、
//! W 版は A 版の今の大きさも断る。

#[cfg(test)]
mod tests;

/// 断ると両方の版で測った cbSize。
const REFUSED: [u32; 2] = [0, 100];

/// 構造の 1 語のバイト数。
const WORD: u32 = 4;

/// cbSize の受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    /// 先頭からこの語数 (cbSize を含む) を中身とする。
    Words(u32),
    /// 何も書かず、最後のエラーを変えずに FALSE。
    Refused,
    /// 測っていない大きさ。
    Unmeasured,
}

/// 版の構造の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 今の構造の語数。
    pub words: u32,
    /// 断ると測った、この版に固有の cbSize。
    pub also_refused: Option<u32>,
}

/// cbSize `size` を版の構造 `layout` でどう受けるか。
///
/// # 契約
/// - 後: 今の大きさかその 4 小さい大きさなら、その語数の [`Sizing::Words`]。0・100・版に固有の大きさは [`Sizing::Refused`]。他は [`Sizing::Unmeasured`] @test(a_size_is_measured_only_at_the_current_and_older_layouts)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub fn sizing(size: u32, layout: Layout) -> Sizing {
    let current = layout.words.saturating_mul(WORD);
    let older = current.saturating_sub(WORD);
    if size == current || size == older {
        Sizing::Words(size / WORD)
    } else if REFUSED.contains(&size) || layout.also_refused == Some(size) {
        Sizing::Refused
    } else {
        Sizing::Unmeasured
    }
}

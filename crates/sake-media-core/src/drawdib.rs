//! DrawDibDraw の、写す矩形の計算。

pub use self::calls::{Blit, Dibs, DrawDibDraw, Msvfw32Case, Paint, draw_dib_close, draw_dib_open};

mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Size;

/// 写す矩形: 写し先の左上と大きさ、元の左上 (画像の左上から) と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 写し先の左上。
    pub to: (i32, i32),
    /// 写し先の大きさ。
    pub size: (i32, i32),
    /// 元の左上。
    pub from: (i32, i32),
    /// 元の大きさ。
    pub source: (i32, i32),
}

/// -1 の大きさ `asked` の代わりの `own`。
///
/// # 契約
/// - 後: `asked` が -1 なら `own`、他は `asked` @kani(msvfw32_own_size)
const fn or_own(asked: i32, own: i32) -> i32 {
    if asked == -1 { own } else { asked }
}

/// 一つの向きの、画像の大きさ `whole` に収めた写し先の始め・元の始め・長さ。`to`・`from` は始め、`len` は両方の長さ。
///
/// # 契約
/// - 拒む: 元の始めが負か、和が 32 ビットに収まらなければ `None`
/// - 後: 元の `[from, from+len)` のうち画像の中の部分。画像の外なら長さ 0 @kani(msvfw32_clipped)
const fn clipped(from: i32, len: i32, whole: i32) -> Option<i32> {
    if from < 0 {
        return None;
    }
    let Some(rest) = whole.checked_sub(from) else { return None };
    let rest = if rest < 0 { 0 } else { rest };
    Some(if len < rest { len } else { rest })
}

/// 画像 `image` (幅と高さ。負の高さは上から下への並び) から写す矩形 `asked` を、-1 の大きさを決めて画像に収めたもの。
///
/// # 契約
/// - 拒む: 元の始めが負、-1 の元の大きさで始めが 0 でない、-1 より小さい大きさ、画像の外に出る伸縮なら `None` (測っていない)
/// - 後: -1 の写し先は元と同じ大きさ、-1 の元は画像の大きさ。画像の外に出る等倍は画像の中の部分 @test(sake::guests drawdib::the_default_host_matches_windows) @test(the_source_is_clipped_to_the_image)
#[must_use]
pub fn placed(asked: Place, image: Size<i32>) -> Option<Place> {
    let image = (image.width, image.height.saturating_abs());
    if (asked.source.0 == -1 && asked.from.0 != 0) || (asked.source.1 == -1 && asked.from.1 != 0) {
        return None;
    }
    let source = (or_own(asked.source.0, image.0), or_own(asked.source.1, image.1));
    let size = (or_own(asked.size.0, source.0), or_own(asked.size.1, source.1));
    if source.0 < 0 || source.1 < 0 || size.0 < 0 || size.1 < 0 {
        return None;
    }
    let inside = (clipped(asked.from.0, source.0, image.0)?, clipped(asked.from.1, source.1, image.1)?);
    if inside == source {
        return Some(Place { size, source, ..asked });
    }
    (size == source).then_some(Place { size: inside, source: inside, ..asked })
}

impl Place {
    /// 下から上への並びの画像 `image` (幅と高さ) の下から数えた、元の矩形の下の行。
    ///
    /// # 契約
    /// - 後: 上から数えた左上と高さを、画像の高さから引いた値 @test(rows_count_from_the_bottom)
    #[must_use]
    pub const fn below(self, image: Size<i32>) -> i32 {
        image.height.saturating_sub(self.from.1).saturating_sub(self.source.1)
    }
}

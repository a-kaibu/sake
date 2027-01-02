//! フィードバックの描き方 (glRenderMode の GL_FEEDBACK): 描く代わりに、形と頂点をバッファに書く (guest/glfeedback.golden、Windows 実機)。

use sake_save::Save;

use crate::select::Taken;

pub mod calls;
pub(crate) mod shapes;

/// 頂点の記録の形 (glFeedbackBuffer の型)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Layout {
    /// GL_2D: 横と縦。
    Plane,
    /// GL_3D: 横・縦・奥行き。
    Space,
    /// GL_3D_COLOR: 横・縦・奥行きと色。
    Colored,
    /// GL_3D_COLOR_TEXTURE: 横・縦・奥行きと色とテクスチャの座標。
    Textured,
    /// GL_4D_COLOR_TEXTURE: 横・縦・奥行き・割る数と色とテクスチャの座標。
    Full,
}

impl Layout {
    /// 語 `word` の形。
    ///
    /// # 契約
    /// - 拒む: GL_2D から GL_4D_COLOR_TEXTURE でなければ `None`
    /// - 後: [`Layout::word`] が `word` @test(layouts_keep_their_words)
    #[must_use]
    pub const fn new(word: u32) -> Option<Layout> {
        Some(match word {
            0x600 => Layout::Plane,
            0x601 => Layout::Space,
            0x602 => Layout::Colored,
            0x603 => Layout::Textured,
            0x604 => Layout::Full,
            _ => return None,
        })
    }

    /// GL_FEEDBACK_BUFFER_TYPE の値。
    ///
    /// # 契約
    /// - 後: [`Layout::new`] の逆 @test(layouts_keep_their_words)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Layout::Plane => 0x600,
            Layout::Space => 0x601,
            Layout::Colored => 0x602,
            Layout::Textured => 0x603,
            Layout::Full => 0x604,
        }
    }

    /// 色を書くか。
    ///
    /// # 契約
    /// - 後: GL_3D_COLOR から後の形は真 @test(layouts_keep_their_words)
    #[must_use]
    pub const fn has_color(self) -> bool {
        matches!(self, Layout::Colored | Layout::Textured | Layout::Full)
    }

    /// テクスチャの座標を書くか。
    ///
    /// # 契約
    /// - 後: GL_3D_COLOR_TEXTURE と GL_4D_COLOR_TEXTURE は真 @test(layouts_keep_their_words)
    #[must_use]
    pub const fn has_coords(self) -> bool {
        matches!(self, Layout::Textured | Layout::Full)
    }
}

/// 記録の種類を表す語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    /// glPassThrough。
    Pass,
    /// 点。
    Point,
    /// 線。
    Line,
    /// 多角形。
    Polygon,
    /// glBitmap。
    Bitmap,
    /// glDrawPixels。
    DrawPixel,
    /// glCopyPixels。
    CopyPixel,
    /// 線の模様が初めから始まる線。
    LineReset,
}

impl Token {
    /// バッファに書く値。
    ///
    /// # 契約
    /// - 後: GL_PASS_THROUGH_TOKEN (0x700) から GL_LINE_RESET_TOKEN (0x707) の単精度の値 @test(vertices_are_written_in_their_layout)
    #[must_use]
    pub const fn value(self) -> f32 {
        match self {
            Token::Pass => 1792.0,
            Token::Point => 1793.0,
            Token::Line => 1794.0,
            Token::Polygon => 1795.0,
            Token::Bitmap => 1796.0,
            Token::DrawPixel => 1797.0,
            Token::CopyPixel => 1798.0,
            Token::LineReset => 1799.0,
        }
    }
}

/// 書く頂点の値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    /// 窓の横・縦・奥行きと、切り取りの w。
    pub place: [f32; 4],
    /// 色。
    pub color: [f32; 4],
    /// テクスチャの座標。
    pub coords: [f32; 4],
}

/// フィードバックの間の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Feeding {
    /// 頂点の記録の形。
    layout: Layout,
    /// 書く語。
    words: Vec<u32>,
    /// 語の数の限り。
    size: usize,
    /// 限りを超えたか。
    over: bool,
}

impl Feeding {
    /// 形 `layout` で、語の数の限りが `size` のバッファへのフィードバックを始める。
    ///
    /// # 契約
    /// - 後: 語は無い @test(words_are_cut_at_the_size)
    #[must_use]
    pub const fn new(layout: Layout, size: usize) -> Feeding {
        Feeding { layout, words: Vec::new(), size, over: false }
    }

    /// 頂点の記録の形。
    ///
    /// # 契約
    /// - 後: [`Feeding::new`] に渡した形 @test(words_are_cut_at_the_size)
    #[must_use]
    pub const fn layout(&self) -> Layout {
        self.layout
    }

    /// 値 `value` を書く。
    ///
    /// # 契約
    /// - 後: 限りまでは語が増え、超えたら覚える @test(words_are_cut_at_the_size)
    pub fn value(&mut self, value: f32) {
        if self.words.len() < self.size {
            self.words.push(value.to_bits());
        } else {
            self.over = true;
        }
    }

    /// 記録の種類 `token` を書く。
    ///
    /// # 契約
    /// - 後: [`Feeding::value`] の [`Token::value`] @test(vertices_are_written_in_their_layout)
    pub fn token(&mut self, token: Token) {
        self.value(token.value());
    }

    /// 頂点 `record` を、形の通りに書く。
    ///
    /// # 契約
    /// - 後: 横・縦、形が持つ奥行き・割る数・色・テクスチャの座標の順 @test(vertices_are_written_in_their_layout)
    pub fn vertex(&mut self, record: &Record) {
        let [x, y, z, w] = record.place;
        let place: &[f32] = match self.layout {
            Layout::Plane => &[x, y],
            Layout::Space | Layout::Colored | Layout::Textured => &[x, y, z],
            Layout::Full => &[x, y, z, w],
        };
        let color = if self.layout.has_color() { record.color.as_slice() } else { &[] };
        let coords = if self.layout.has_coords() { record.coords.as_slice() } else { &[] };
        for &value in place.iter().chain(color).chain(coords) {
            self.value(value);
        }
    }

    /// フィードバックを終える。
    ///
    /// # 契約
    /// - 後: 限りまでの語と、語の数。限りを超えたら -1 @test(words_are_cut_at_the_size)
    #[must_use]
    pub fn finish(self) -> Taken {
        let hits = match i32::try_from(self.words.len()) {
            Ok(count) if !self.over => count,
            Ok(_) | Err(_) => -1,
        };
        Taken { words: self.words, hits }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Feeding, Layout, Record, Token};

    proptest! {
        /// 形の語は往復し、色と座標を持つ形は後ろの三つと二つ。
        #[test]
        fn layouts_keep_their_words(word in 0x5f0u32..0x610) {
            match Layout::new(word) {
                Some(layout) => prop_assert_eq!((layout.word(), layout.has_color(), layout.has_coords()), (word, word >= 0x602, word >= 0x603)),
                None => prop_assert!(!(0x600..=0x604).contains(&word)),
            }
        }

        /// 限りまで書き、超えたら -1。
        #[test]
        fn words_are_cut_at_the_size(size in 0usize..12, count in 0usize..12) {
            let mut feeding = Feeding::new(Layout::Plane, size);
            prop_assert_eq!(feeding.layout(), Layout::Plane);
            for _ in 0..count {
                feeding.value(1.0);
            }
            let taken = feeding.finish();
            prop_assert_eq!(taken.words.len(), count.min(size));
            prop_assert_eq!(taken.hits, if count > size { -1 } else { i32::try_from(count).unwrap() });
        }

        /// 頂点の記録は、形の持つ値の数になる。
        #[test]
        fn vertices_are_written_in_their_layout(word in 0x600u32..=0x604, x in any::<f32>()) {
            let layout = Layout::new(word).unwrap();
            let mut feeding = Feeding::new(layout, 64);
            feeding.token(Token::Point);
            feeding.vertex(&Record { place: [x, 1.0, 2.0, 3.0], color: [4.0; 4], coords: [5.0; 4] });
            let words = feeding.finish().words;
            let count = [2usize, 3, 7, 11, 12][usize::try_from(word.saturating_sub(0x600)).unwrap()];
            prop_assert_eq!(words.len(), count.saturating_add(1));
            prop_assert_eq!(&words[..3], &[1793.0f32.to_bits(), x.to_bits(), 1.0f32.to_bits()]);
        }
    }
}

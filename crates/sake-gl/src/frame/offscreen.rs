//! 画面の外の画像を面にして、描いた後に取り出す。

use super::*;
use crate::format::Origin;

/// 画面の外へ描く面の形式: 色とアルファが 8 ビットずつ、奥行き 32 ビット、一枚。
pub(crate) const OFFSCREEN: Format = Format { color: Color::Bits32, kind: Kind::Rgba, buffers: Buffers::Single, depth: Depth::Bits32, origin: Origin::Generic };

/// 面の中身。下の行から。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Images {
    /// 色とアルファ。
    pub color: Vec<[u8; 4]>,
    /// 奥行き。
    pub depth: Vec<u64>,
    /// ステンシル。
    pub stencil: Vec<u8>,
}

impl Frame {
    /// `images` を持つ、幅と高さ `size` の面。画素の足りない面は 0。
    ///
    /// # 契約
    /// - 後: [`Frame::images`] が同じ中身を返す @test(images_go_in_and_out)
    #[must_use]
    pub(crate) fn offscreen(([width, height], depth): ([u32; 2], Depth), images: &Images) -> Frame {
        let mut frame = Frame::new(Format { depth, ..OFFSCREEN }, Size { width, height });
        let channels = frame.channels();
        for (to, &[red, green, blue, _]) in frame.front.iter_mut().zip(&images.color) {
            *to = channels.pack([red, green, blue]);
        }
        for (to, &[.., alpha]) in frame.alpha.iter_mut().zip(&images.color) {
            *to = alpha;
        }
        for (to, &from) in frame.depth.iter_mut().zip(&images.depth) {
            *to = from;
        }
        for (to, &from) in frame.stencil.iter_mut().zip(&images.stencil) {
            *to = from;
        }
        frame
    }

    /// この面が持つ標本の、画素の中心からの位置。描く形はその位置で画素に掛かるかを決める。
    ///
    /// # 契約
    /// - 後: [`Frame::sample`] が同じ値を返す @test(images_go_in_and_out)
    #[must_use]
    pub(crate) const fn sampling(mut self, sample: Option<[i8; 2]>) -> Frame {
        self.sample = sample;
        self
    }

    /// 面の中身。
    ///
    /// # 契約
    /// - 後: 色とアルファ、奥行き、ステンシル @test(images_go_in_and_out)
    #[must_use]
    pub(crate) fn images(&self) -> Images {
        let channels = self.channels();
        let color = self.front.iter().zip(&self.alpha).map(|(&raw, &alpha)| {
            let [red, green, blue] = channels.unpack(raw);
            [red, green, blue, alpha]
        });
        Images { color: color.collect(), depth: self.depth.clone(), stencil: self.stencil.clone() }
    }
}

//! 帯のビットマップを作って描く頼み。何をどの順で描くかは処理が決め、殻は一つずつ gdi32 に頼む。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::strip::{Grain, Place, Share, Stamp};
use sake_gdi32_core::surface::Rgb;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};

use crate::pixels::{Cell, Key, TOP, cleared, screen, speckled};
use crate::sysart::Art;
use crate::imagelist::List;

/// 白黒のマスクの白い画素の値。
pub const WHITE: u32 = 0x00FF_FFFF;

/// ビットマップの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bitmap {
    /// 前からあるビットマップ。
    Held(Hgdi),
    /// 同じ頼みの中で作った何番目か (0 から)。
    Made(usize),
}

/// 写す先か写す元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// ビットマップ。
    Bitmap(Bitmap),
    /// DC。
    Dc(u32),
}

/// 画素を一つずつ書き換える方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// 全て 0 にする。
    Zero,
    /// 上の 8 ビットだけを 0 にする。
    Cleared,
    /// 帯の中の横と縦の和が奇数の画素を白くする。
    Screen,
    /// システムの一覧の絵の色。透ける画素は 0。
    Art(Art, Cel),
    /// システムの一覧の絵のマスク。透ける画素は白、他は黒。
    ArtMask(Art, Cel),
}

/// システムの一覧の絵を描く枠。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cel {
    /// 枠の左上。
    pub corner: Point<i32>,
    /// 枠の大きさ。
    pub side: Size<u32>,
}

impl Edit {
    /// 位置 `at` の画素 `old` の新しい値。
    #[must_use]
    pub fn pixel(self, at: Cell, old: u32) -> u32 {
        let point = at;
        match self {
            Self::Zero => 0,
            Self::Cleared => cleared(old),
            Self::Screen => screen(at, old),
            Self::Art(art, cel) => art.pixel_in(cel.side, cel.corner, Point { x: point.x, y: point.y }).absent(Absent::Empty, 0),
            Self::ArtMask(art, cel) => {
                if art.pixel_in(cel.side, cel.corner, Point { x: point.x, y: point.y }).is_some() {
                    0
                } else {
                    WHITE
                }
            }
        }
    }
}

/// 一つの描く手順。
#[derive(Debug, PartialEq, Eq)]
pub enum Cmd {
    /// 画素が全て 0 の帯のビットマップを作る。
    Make {
        /// 画素の形。
        grain: Grain,
        /// 幅と高さ。
        size: Size<u32>,
    },
    /// 画素の並びから、32 ビットの装置のビットマップを作る。
    Color {
        /// 幅と高さ。
        size: Size<u32>,
        /// 画素。
        pixels: Pixels,
    },
    /// 画素の並びから、白黒の装置のビットマップを作る。
    Monochrome {
        /// 幅と高さ。
        size: Size<u32>,
        /// 画素。
        colors: Vec<Rgb>,
    },
    /// ビットマップや DC の一部を写す。
    Stamp {
        /// 写す先。
        onto: Target,
        /// 写す元。
        source: Target,
        /// 位置と大きさ。
        place: Place,
        /// 写し方。
        stamp: Stamp,
    },
    /// ビットマップの全体を別のビットマップの左上へ写す。
    CopyAll {
        /// 写す先。
        onto: Bitmap,
        /// 写す元。
        source: Bitmap,
    },
    /// マスクの白い画素を色にする。
    Tint {
        /// 色の帯。
        bitmap: Bitmap,
        /// マスクの帯。
        mask: Bitmap,
        /// 位置と大きさ。
        place: Place,
        /// 色。
        color: Rgb,
    },
    /// 矩形の画素を書き換える。
    Edit {
        /// ビットマップ。
        bitmap: Bitmap,
        /// 左上と大きさ。
        area: [i32; 4],
        /// 書き換え方。
        edit: Edit,
    },
    /// 透かす色の画素を、マスクで白に、元のビットマップで黒にする。
    Key {
        /// 元のビットマップ。
        image: Bitmap,
        /// 同じ大きさの白黒のマスク。
        mask: Bitmap,
        /// 透かす色。
        key: Key,
        /// 幅と高さ。
        size: Size<u32>,
    },
    /// 色を混ぜる。
    Mix {
        /// ビットマップ。
        bitmap: Bitmap,
        /// 位置と大きさ。
        place: Place,
        /// 混ぜる色 (`None` なら写す先の画素)。
        other: Option<Rgb>,
        /// 割合。
        share: Share,
    },
    /// 画像とマスクの画素を読み、一つおきの画素を色にして `into` に置く。
    Speckle {
        /// 大きさ `size` のビットマップ。
        into: Bitmap,
        /// 色の帯。
        image: Bitmap,
        /// マスクの帯。
        mask: Option<Bitmap>,
        /// 帯の中の左上と大きさ。
        area: [i32; 4],
        /// 色。
        color: Rgb,
    },
    /// ビットマップを消す。
    Delete(Bitmap),
}

/// 手順の並びを作る。
#[derive(Debug, Default)]
pub struct Script {
    commands: Vec<Cmd>,
    made: usize,
}

/// 色の帯とマスクの帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strips {
    /// 色の帯。
    pub image: Bitmap,
    /// マスクの帯。
    pub mask: Option<Bitmap>,
}

impl Strips {
    /// 並び `list` の今の帯。
    #[must_use]
    pub fn of(list: &List) -> Self {
        Self { image: Bitmap::Held(list.image), mask: list.mask.map(Bitmap::Held) }
    }

    /// 色の帯、マスクの帯の順。
    #[must_use]
    pub fn bitmaps(self) -> Vec<Bitmap> {
        [Some(self.image), self.mask].into_iter().flatten().collect()
    }
}

impl Script {
    /// 手順を足す。
    pub fn push(&mut self, command: Cmd) {
        self.commands.push(command);
    }

    /// ビットマップを作る手順を足し、そのビットマップを返す。
    pub fn make(&mut self, grain: Grain, Size { width, height }: Size<u32>) -> Bitmap {
        self.made_by(Cmd::Make { grain, size: Size { width, height } })
    }

    /// ビットマップを一つ作る手順 `command` を足し、そのビットマップを返す。
    pub fn made_by(&mut self, command: Cmd) -> Bitmap {
        let made = Bitmap::Made(self.made);
        self.made = self.made.saturating_add(1);
        self.push(command);
        made
    }

    /// 作ったビットマップの数。
    #[must_use]
    pub const fn made(&self) -> usize {
        self.made
    }

    /// 手順の後で、大きさ `size` の色の面 `color` とマスク `mask` からアイコンを作る頼みにする。
    #[must_use]
    pub fn faces(self, api: &'static str, size: Size<u32>, color: Bitmap, mask: Bitmap) -> Request {
        Request::Faces { api, commands: self.commands, size, color, mask }
    }

    /// 頼みにする。
    #[must_use]
    pub fn run(self, api: &'static str) -> Request {
        Request::Run { api, commands: self.commands }
    }
}

/// 一つおきの画素を色にした画像の画素。`image` と `mask` は帯から読んだ値。
#[must_use]
pub fn speckle(at: Cell, image: Option<u32>, mask: Option<u32>, color: Rgb) -> u32 {
    let covers = mask.is_some_and(|mask| mask & !TOP != 0);
    speckled(Point { x: at.x, y: at.y }, image, covers, color)
}

mod asks;
#[cfg(test)]
mod tests;

pub use asks::{Colors, Glyph, Request, Shape, Survey, Told};

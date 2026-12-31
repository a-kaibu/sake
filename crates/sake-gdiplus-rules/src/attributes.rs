//! `ImageAttributes` の状態と、絵の色の変え方。
//!
//! 指定は種類 (既定と絵) ごとに持つ。絵を描くときは絵の指定があればそれを、一度も無ければ既定の指定を使う。絵の指定をした後で
//! 無効にすると、既定も使わない (guest/gdipia.golden)。

#[cfg(test)]
mod tests;

use sake_save::Save;

use crate::paint::recolor::{ColorKey, Grays, Matrix5, Recolor};
use crate::paint::wrap::Wrap;
use sake_num::{Absent, OrAbsent as _};

/// 種類の番号の上限 (`ColorAdjustType` の既定・絵・筆・ペン・文字)。
pub const LAST_TYPE: u32 = 4;
/// 既定の種類。
const DEFAULT_TYPE: u32 = 0;
/// 絵の種類。
const BITMAP_TYPE: u32 = 1;
/// 灰色を残す指定 (`ColorMatrixFlagsSkipGrays`)。
const SKIP_GRAYS: u32 = 1;
/// 灰色に別の行列を掛ける指定 (`ColorMatrixFlagsAltGray`)。
pub const ALT_GRAY: u32 = 2;

/// 一つの種類に指定した色の行列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Matrixed {
    /// 掛ける行列。
    pub matrix: Matrix5,
    /// 灰色用の行列 (指定の旗が別の行列のとき)。
    pub gray: Matrix5,
    /// 灰色の扱いの旗。
    pub flags: u32,
}

/// 一つの種類の指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Adjust {
    /// 色の行列。
    matrix: Option<Matrixed>,
    /// 色のキー。
    key: Option<ColorKey>,
    /// 絵の外の画素の拾い方。種類に依らず、描くときに [`Attributes`] が入れる。
    wrap: Option<Wrap>,
}

impl Adjust {
    /// 不透明度を掛けていない色 `pixel` を変えた色。色のキーは行列より先に、元の色で調べる (guest/gdipck.golden)。
    ///
    /// # 契約
    /// - 後: キーの範囲の色は不透明度を 0 にしてから、行列があれば旗の扱いで掛ける @test(sake_gdiplus_rules::attributes::tests::the_key_comes_before_the_matrix)
    #[must_use]
    pub fn apply(&self, pixel: u32) -> u32 {
        let pixel = match self.key {
            Some(key) => key.keyed(pixel),
            None => pixel,
        };
        let Some(Matrixed { matrix, gray, flags }) = &self.matrix else { return pixel };
        let grays = match *flags {
            SKIP_GRAYS => Grays::Kept,
            ALT_GRAY => Grays::Other(gray),
            _ => Grays::Matrix,
        };
        Recolor { matrix, grays }.apply(pixel)
    }

    /// 絵の外の画素の拾い方。
    #[must_use]
    pub const fn wrap(&self) -> Option<Wrap> {
        self.wrap
    }

    /// 折り返しの他に何も指定していないか。
    #[must_use]
    pub const fn only_wraps(&self) -> bool {
        self.matrix.is_none() && self.key.is_none()
    }

    /// 何も指定していないか。
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `ImageAttributes` の中身。
#[derive(Clone, Debug, Default, Save)]
pub struct Attributes {
    /// 既定の種類の指定。
    default: Adjust,
    /// 絵の種類の指定。
    bitmap: Adjust,
    /// 絵の種類を一度でも指定したか。
    bitmap_set: bool,
    /// 絵の外の画素の拾い方 (種類ごとではない)。
    pub wrap: Option<Wrap>,
    /// 筆の種類の指定。これとペンと文字の指定は、絵を描くのには使わないが、絵の筆の画素の並びを変える。
    brush: Adjust,
    /// ペンの種類の指定。
    pen: Adjust,
    /// 文字の種類の指定。
    text: Adjust,
}

/// 筆の種類 (`ColorAdjustTypeBrush`)。
const BRUSH_TYPE: u32 = 2;

/// ペンの種類 (`ColorAdjustTypePen`)。
const PEN_TYPE: u32 = 3;

/// 文字の種類 (`ColorAdjustTypeText`)。
const TEXT_TYPE: u32 = 4;

/// `WrapModeClamp`。
const CLAMP_MODE: u32 = 4;

/// 絵の属性を通して絵の筆を作るときの指定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Textured {
    /// 筆の塗り方。属性が指定しなければ 4 (Clamp)。
    pub wrap: u32,
    /// どれかの種類に色の指定があるか。あれば写しは不透明度を掛けない色になる。
    pub converted: bool,
    /// 写しの色を変える指定。
    pub adjust: Option<Adjust>,
}

/// 種類の指定の一つを替える変更。
#[derive(Clone, Copy, Debug)]
pub enum Change {
    /// 色の行列。`None` は無効。
    Matrix(Option<Matrixed>),
    /// 色のキー。`None` は無効。
    Key(Option<ColorKey>),
}

impl Attributes {
    /// 絵を描くときに使う指定。何も無ければ `None`。
    ///
    /// # 契約
    /// - 後: 絵の種類を一度でも指定していれば絵の指定、他は既定の指定に、折り返しを入れたもの @test(sake_gdiplus_rules::attributes::tests::the_bitmap_setting_hides_the_default)
    #[must_use]
    pub fn for_bitmap(&self) -> Option<Adjust> {
        let held = Adjust { wrap: self.wrap, ..if self.bitmap_set { self.bitmap } else { self.default } };
        (!held.is_empty()).then_some(held)
    }

    /// この属性を通して作る絵の筆の指定。塗り方が 4 より大きければ `None`。
    ///
    /// # 契約
    /// - 後: 塗り方は指定した番号か 4、色を直すのはどれかの種類に指定があるとき、色を変えるのは [`Attributes::for_bitmap`] の指定 (guest/gdiptxia.golden) @proptest(sake_gdiplus_rules::attributes::tests::a_texture_follows_every_type_but_paints_like_a_bitmap)
    #[must_use]
    pub fn textured(&self) -> Option<Textured> {
        let wrap = self.wrap.map(|wrap| wrap.mode).absent(Absent::Omitted, CLAMP_MODE);
        let converted = [self.default, self.bitmap, self.brush, self.pen, self.text].iter().any(|held| !Adjust { wrap: None, ..*held }.is_empty());
        (wrap <= CLAMP_MODE).then_some(Textured { wrap, converted, adjust: self.for_bitmap() })
    }

    /// 種類 `kind` の指定を替える。
    pub fn set(&mut self, kind: u32, change: Change) {
        let held = match kind {
            DEFAULT_TYPE => &mut self.default,
            BITMAP_TYPE => &mut self.bitmap,
            BRUSH_TYPE => &mut self.brush,
            PEN_TYPE => &mut self.pen,
            TEXT_TYPE => &mut self.text,
            _ => return,
        };
        match change {
            Change::Matrix(matrix) => held.matrix = matrix,
            Change::Key(key) => held.key = key,
        }
        self.bitmap_set = self.bitmap_set || kind == BITMAP_TYPE && !held.is_empty();
    }
}

//! `GpImageAttributes` のうち、色の行列を扱う関数。
//!
//! 指定は種類 (既定と絵) ごとに持つ。絵を描くときは絵の指定があればそれを、一度も無ければ既定の指定を使う。絵の指定をした後で
//! 無効にすると、既定も使わない (guest/gdipia.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Bool32, Color, EnumNumber, GpAttributes};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::paint::recolor::{ColorKey, Grays, Matrix5, Recolor};
use sake_save::Save;
use sake_vector::real::Real;
use sake_gdiplus_rules::paint::wrap::Wrap;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::objects;
use crate::status::{Answer, Status};

/// `ImageAttributes` の関数。
pub static APIS: [Api; 6] = [
    api!(Gdiplus, "GdipCreateImageAttributes", create),
    api!(Gdiplus, "GdipCloneImageAttributes", clone),
    api!(Gdiplus, "GdipDisposeImageAttributes", dispose),
    api!(Gdiplus, "GdipSetImageAttributesColorMatrix", set_color_matrix),
    api!(Gdiplus, "GdipSetImageAttributesColorKeys", set_color_keys),
    api!(Gdiplus, "GdipSetImageAttributesWrapMode", set_wrap_mode),
];

/// 種類の番号の上限 (`ColorAdjustType` の既定・絵・筆・ペン・文字)。
const LAST_TYPE: u32 = 4;
/// 既定の種類。
const DEFAULT_TYPE: u32 = 0;
/// 絵の種類。
const BITMAP_TYPE: u32 = 1;
/// 灰色を残す指定 (`ColorMatrixFlagsSkipGrays`)。
const SKIP_GRAYS: u32 = 1;
/// 灰色に別の行列を掛ける指定 (`ColorMatrixFlagsAltGray`)。
const ALT_GRAY: u32 = 2;

/// 一つの種類に指定した色の行列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Matrixed {
    /// 掛ける行列。
    matrix: Matrix5,
    /// 灰色用の行列 (指定の旗が別の行列のとき)。
    gray: Matrix5,
    /// 灰色の扱いの旗。
    flags: u32,
}

/// 一つの種類の指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Adjust {
    /// 色の行列。
    matrix: Option<Matrixed>,
    /// 色のキー。
    key: Option<ColorKey>,
    /// 絵の外の画素の拾い方。種類に依らず、描くときに [`Attributes`] が入れる。
    wrap: Option<Wrap>,
}

impl Adjust {
    /// 不透明度を掛けていない色 `pixel` を変えた色。色のキーは行列より先に、元の色で調べる (guest/gdipck.golden)。
    pub(super) fn apply(&self, pixel: u32) -> u32 {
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
    pub(super) const fn wrap(&self) -> Option<Wrap> {
        self.wrap
    }

    /// 折り返しの他に何も指定していないか。
    pub(super) const fn only_wraps(&self) -> bool {
        self.matrix.is_none() && self.key.is_none()
    }

    /// 何も指定していないか。
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `ImageAttributes` の中身。
#[derive(Clone, Debug, Default, Save)]
pub(super) struct Attributes {
    /// 既定の種類の指定。
    default: Adjust,
    /// 絵の種類の指定。
    bitmap: Adjust,
    /// 絵の種類を一度でも指定したか。
    bitmap_set: bool,
    /// 絵の外の画素の拾い方 (種類ごとではない)。
    wrap: Option<Wrap>,
}

/// 種類の指定の一つを替える変更。
#[derive(Clone, Copy, Debug)]
pub(super) enum Change {
    /// 色の行列。`None` は無効。
    Matrix(Option<Matrixed>),
    /// 色のキー。`None` は無効。
    Key(Option<ColorKey>),
}

impl Attributes {
    /// 絵を描くときに使う指定。何も無ければ `None`。
    pub(super) fn for_bitmap(&self) -> Option<Adjust> {
        let held = Adjust { wrap: self.wrap, ..if self.bitmap_set { self.bitmap } else { self.default } };
        (!held.is_empty()).then_some(held)
    }

    /// 種類 `kind` の指定を替える。
    fn set(&mut self, kind: u32, change: Change) {
        let held = match kind {
            DEFAULT_TYPE => &mut self.default,
            BITMAP_TYPE => &mut self.bitmap,
            _ => return,
        };
        match change {
            Change::Matrix(matrix) => held.matrix = matrix,
            Change::Key(key) => held.key = key,
        }
        self.bitmap_set = self.bitmap_set || kind == BITMAP_TYPE && !held.is_empty();
    }
}

/// `GdipCreateImageAttributes(出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は何も指定していないもののポインタを書いて Ok @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va,)) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Gdiplus>, (out,): (Va,)) -> Result<Reply, End> {
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, "GdipCreateImageAttributes", Attributes::default(), out),
    }
}

/// `GdipCloneImageAttributes(属性, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`objects::give_object`] の拒むもの
/// - 後: どちらかが NULL なら InvalidParameter、他は同じ指定の写しのポインタを書いて Ok @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpAttributes, Va)) -> Result<Reply, End>)]
fn clone(ctx: &mut Ctx<'_, '_, Gdiplus>, (attributes, out): (GpAttributes, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneImageAttributes";
    match objects::held_for_output::<Attributes>(ctx, API, attributes.0, out)? {
        Ok(copy) => objects::give_object(ctx, API, copy, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipDisposeImageAttributes(属性)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpAttributes,)) -> Result<Reply, End>)]
fn dispose(ctx: &mut Ctx<'_, '_, Gdiplus>, (attributes,): (GpAttributes,)) -> Result<Reply, End> {
    objects::discard_object::<Attributes>(ctx, "GdipDisposeImageAttributes", attributes.0)
}

/// 番地 `at` の 25 個の REAL。
///
/// # 契約
/// - 拒む: 有限でない値なら `ColorMatrixNumber`、[`objects::read_rows`] の拒むもの
/// - 後: 読んだ行列。触れられなければ access violation の答え @test(sake::guests gdipia::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Va) -> Result<Result<[Real; _], Reply>, End>)]
fn matrix_at(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, at: Va) -> Result<Result<Matrix5, Reply>, End> {
    let rows = match objects::read_rows::<5>(ctx, api, (at, 5))? {
        Ok(rows) => rows,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut matrix = [Real::ZERO; 25];
    for (to, from) in matrix.iter_mut().zip(rows.as_flattened()) {
        *to = Real::from_bits(*from);
    }
    if matrix.iter().all(|value| value.is_finite()) { Ok(Ok(matrix)) } else { Err(unsupported(api, GdiplusCase::ColorMatrixNumber)) }
}

/// `GdipSetImageAttributesColorMatrix(属性, 種類, 有効, 行列, 灰色の行列, 旗)`。
///
/// # 契約
/// - 拒む: [`matrix_at`] と [`objects::held_mut`] の拒むもの
/// - 後: 属性が NULL、種類が 4 より大きい、有効なのに行列が NULL か旗が 2 より大きいか別の灰色の行列が NULL なら InvalidParameter。
///   他は指定を替えて Ok @test(sake::guests gdipia::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpAttributes, EnumNumber, Bool32, Va, Va, EnumNumber)) -> Result<Reply, End>)]
fn set_color_matrix(ctx: &mut Ctx<'_, '_, Gdiplus>, (attributes, kind, enable, color, gray, flags): (GpAttributes, EnumNumber, Bool32, Va, Va, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipSetImageAttributesColorMatrix";
    if let Err(status) = objects::held_object::<Attributes>(ctx, API, attributes.0)? {
        return Ok(status.reply());
    }
    let (kind, flags) = (kind.0, flags.0);
    if kind > LAST_TYPE {
        return Ok(Status::InvalidParameter.reply());
    }
    let adjust = if enable.0 == 0 {
        None
    } else {
        if color.get() == 0 || flags > ALT_GRAY || (flags == ALT_GRAY && gray.get() == 0) {
            return Ok(Status::InvalidParameter.reply());
        }
        let matrix = match matrix_at(ctx, API, color)? {
            Ok(matrix) => matrix,
            Err(reply) => return Ok(reply),
        };
        let gray = if flags == ALT_GRAY {
            match matrix_at(ctx, API, gray)? {
                Ok(gray) => gray,
                Err(reply) => return Ok(reply),
            }
        } else {
            matrix
        };
        Some(Matrixed { matrix, gray, flags })
    };
    match objects::held_mut::<Attributes>(ctx, API, attributes.0)? {
        Ok(held) => held.set(kind, Change::Matrix(adjust)),
        Err(status) => return Ok(status.reply()),
    }
    Ok(Status::Ok.reply())
}

/// `GdipSetImageAttributesColorKeys(属性, 種類, 有効, 下の色, 上の色)`。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: 属性が NULL、種類が 4 より大きい、有効なのにどれかの成分で下の色が上の色より大きいなら InvalidParameter。
///   他は指定を替えて Ok @test(sake::guests gdipck::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpAttributes, EnumNumber, Bool32, Color, Color)) -> Result<Reply, End>)]
fn set_color_keys(ctx: &mut Ctx<'_, '_, Gdiplus>, (attributes, kind, enable, low, high): (GpAttributes, EnumNumber, Bool32, Color, Color)) -> Result<Reply, End> {
    const API: &str = "GdipSetImageAttributesColorKeys";
    if let Err(status) = objects::held_object::<Attributes>(ctx, API, attributes.0)? {
        return Ok(status.reply());
    }
    let key = ColorKey { low: low.0, high: high.0 };
    if kind.0 > LAST_TYPE || (enable.0 != 0 && !key.ordered()) {
        return Ok(Status::InvalidParameter.reply());
    }
    match objects::held_mut::<Attributes>(ctx, API, attributes.0)? {
        Ok(held) => held.set(kind.0, Change::Key((enable.0 != 0).then_some(key))),
        Err(status) => return Ok(status.reply()),
    }
    Ok(Status::Ok.reply())
}

/// `GdipSetImageAttributesWrapMode(属性, 塗り方, 外の色, clamp)`。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: 属性が NULL なら InvalidParameter。他はどの番号も受けて指定を替え Ok。clamp は使わない @test(sake::guests gdipwm::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpAttributes, EnumNumber, Color, Bool32)) -> Result<Reply, End>)]
fn set_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (attributes, mode, color, _clamp): (GpAttributes, EnumNumber, Color, Bool32)) -> Result<Reply, End> {
    const API: &str = "GdipSetImageAttributesWrapMode";
    match objects::held_mut::<Attributes>(ctx, API, attributes.0)? {
        Ok(held) => held.wrap = Some(Wrap { mode: mode.0, color: color.0 }),
        Err(status) => return Ok(status.reply()),
    }
    Ok(Status::Ok.reply())
}

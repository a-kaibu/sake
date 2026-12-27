//! `GpImageAttributes` のうち、色の行列を扱う関数。
//!
//! 指定は種類 (既定と絵) ごとに持つ。絵を描くときは絵の指定があればそれを、一度も無ければ既定の指定を使う。絵の指定をした後で
//! 無効にすると、既定も使わない (guest/gdipia.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Bool32, EnumNumber, GpAttributes};
use sake::win::ctx::Ctx;
use sake_gdiplus_rules::paint::recolor::{Grays, Matrix5, Recolor};
use sake_save::Save;
use sake_vector::real::Real;

use crate::Gdiplus;
use crate::cases::GdiplusCase;
use crate::objects;
use crate::status::{Answer, Status};

/// `ImageAttributes` の関数。
pub static APIS: [Api; 4] = [
    api!(Gdiplus, "GdipCreateImageAttributes", create),
    api!(Gdiplus, "GdipCloneImageAttributes", clone),
    api!(Gdiplus, "GdipDisposeImageAttributes", dispose),
    api!(Gdiplus, "GdipSetImageAttributesColorMatrix", set_color_matrix),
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
pub(super) struct Adjust {
    /// 掛ける行列。
    #[save(1)]
    matrix: Matrix5,
    /// 灰色用の行列 (指定の旗が別の行列のとき)。
    #[save(2)]
    gray: Matrix5,
    /// 灰色の扱いの旗。
    #[save(3)]
    flags: u32,
}

impl Adjust {
    /// 不透明度を掛けていない色 `pixel` を変えた色。
    pub(super) fn apply(&self, pixel: u32) -> u32 {
        let grays = match self.flags {
            SKIP_GRAYS => Grays::Kept,
            ALT_GRAY => Grays::Other(&self.gray),
            _ => Grays::Matrix,
        };
        Recolor { matrix: &self.matrix, grays }.apply(pixel)
    }
}

/// `ImageAttributes` の中身。
#[derive(Clone, Debug, Default, Save)]
pub(super) struct Attributes {
    /// 既定の種類の指定。
    #[save(1)]
    default: Option<Adjust>,
    /// 絵の種類の指定。
    #[save(2)]
    bitmap: Option<Adjust>,
    /// 絵の種類を一度でも指定したか。
    #[save(3)]
    bitmap_set: bool,
}

impl Attributes {
    /// 絵を描くときに使う指定。
    pub(super) const fn for_bitmap(&self) -> Option<Adjust> {
        if self.bitmap_set { self.bitmap } else { self.default }
    }

    /// 種類 `kind` の指定を替える。`None` は無効。
    const fn set(&mut self, kind: u32, adjust: Option<Adjust>) {
        match kind {
            DEFAULT_TYPE => self.default = adjust,
            BITMAP_TYPE => {
                self.bitmap_set = self.bitmap_set || adjust.is_some();
                self.bitmap = adjust;
            }
            _ => {}
        }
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
        Some(Adjust { matrix, gray, flags })
    };
    match objects::held_mut::<Attributes>(ctx, API, attributes.0)? {
        Ok(held) => held.set(kind, adjust),
        Err(status) => return Ok(status.reply()),
    }
    Ok(Status::Ok.reply())
}

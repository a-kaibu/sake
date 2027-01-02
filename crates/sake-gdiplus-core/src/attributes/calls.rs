//! `GpImageAttributes` のうち、色の行列を扱う 6 個の関数。どの関数も最後のエラーを変えない (guest/gdipia.golden)。

use sake_gdiplus_rules::attributes::{ALT_GRAY, Attributes, Change, LAST_TYPE, Matrixed};
use sake_gdiplus_rules::paint::recolor::{ColorKey, Matrix5};
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_gdiplus_rules::status::Status;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::{Bool32, Color, EnumNumber, GpAttributes};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::GdiplusCase;
use crate::objects::{Shelf, answer, give_to, held, held_mut, refused, rows};

#[cfg(test)]
mod tests;

/// `ImageAttributes` の関数の借りる状態。
pub struct State<'a> {
    /// GDI+ が起きているか。
    pub running: bool,
    /// これまでに渡した物の数。
    pub made: &'a mut u32,
    /// `ImageAttributes` の表。
    pub attributes: &'a mut BTreeMap<u32, Attributes>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 中身 `attributes` を渡す。
    fn give(&mut self, attributes: Attributes, out: HandleOut) -> Result<Answer, Halt> {
        give_to(Shelf { made: &mut *self.made, table: &mut *self.attributes }, &mut self.guest, attributes, out)
    }

    /// 番地 `at` の 25 個の REAL。有限でない値は扱わない。
    fn matrix_at(&mut self, at: Va) -> Result<Matrix5, Halt> {
        let found = rows::<5>(&mut self.guest, at, 5)?;
        let mut matrix = [Real::ZERO; 25];
        for (to, from) in matrix.iter_mut().zip(found.as_flattened()) {
            *to = Real::from_bits(*from);
        }
        if matrix.iter().all(|value| value.is_finite()) { Ok(matrix) } else { Err(Halt::Refused(GdiplusCase::ColorMatrixNumber.into())) }
    }

    /// `attributes` の指定を替えて Ok。
    fn change(&mut self, attributes: GpAttributes, change: impl FnOnce(&mut Attributes)) -> Result<Answer, Halt> {
        Ok(answer(match held_mut(self.attributes, attributes.0)? {
            Ok(held) => {
                change(held);
                Status::Ok
            }
            Err(status) => status,
        }))
    }
}

/// `GdipCreateImageAttributes(出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は何も指定していないもののポインタを書いて Ok @test(sake_gdiplus_core::attributes::calls::tests::attributes_are_made_copied_and_disposed)
pub fn create_image_attributes(mut state: State<'_>, (out,): (HandleOut,)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Attributes::default(), out),
    }
}

/// `GdipCloneImageAttributes(属性, 出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: どちらかが NULL なら InvalidParameter、他は同じ指定の写しのポインタを書いて Ok @test(sake_gdiplus_core::attributes::calls::tests::attributes_are_made_copied_and_disposed)
pub fn clone_image_attributes(mut state: State<'_>, (attributes, out): (GpAttributes, HandleOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let copy = match held(state.attributes, attributes.0)? {
        Ok(held) => held.clone(),
        Err(status) => return Ok(answer(status)),
    };
    state.give(copy, out)
}

/// `GdipDisposeImageAttributes(属性)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: NULL なら InvalidParameter、他は消して Ok @test(sake_gdiplus_core::attributes::calls::tests::attributes_are_made_copied_and_disposed)
pub fn dispose_image_attributes(state: State<'_>, (attributes,): (GpAttributes,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.attributes, attributes.0)? {
        return Ok(answer(status));
    }
    state.attributes.remove(&attributes.0);
    Ok(answer(Status::Ok))
}

/// `GdipSetImageAttributesColorMatrix(属性, 種類, 有効, 行列, 灰色の行列, 旗)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、有限でない値は `ColorMatrixNumber`、読めなければ access violation で指定は変わらない
/// - 後: 属性が NULL、種類が 4 より大きい、有効なのに行列が NULL か旗が 2 より大きいか別の灰色の行列が NULL なら InvalidParameter。他は指定を替えて Ok @test(sake_gdiplus_core::attributes::calls::tests::a_color_matrix_is_checked_and_kept)
pub fn set_image_attributes_color_matrix(mut state: State<'_>, (attributes, kind, enable, color, gray, flags): (GpAttributes, EnumNumber, Bool32, Va, Va, EnumNumber)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.attributes, attributes.0)? {
        return Ok(answer(status));
    }
    let (kind, flags) = (kind.0, flags.0);
    if kind > LAST_TYPE {
        return Ok(answer(Status::InvalidParameter));
    }
    let adjust = if enable.0 == 0 {
        None
    } else {
        if color.get() == 0 || flags > ALT_GRAY || (flags == ALT_GRAY && gray.get() == 0) {
            return Ok(answer(Status::InvalidParameter));
        }
        let matrix = state.matrix_at(color)?;
        let gray = if flags == ALT_GRAY { state.matrix_at(gray)? } else { matrix };
        Some(Matrixed { matrix, gray, flags })
    };
    state.change(attributes, |held| held.set(kind, Change::Matrix(adjust)))
}

/// `GdipSetImageAttributesColorKeys(属性, 種類, 有効, 下の色, 上の色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 属性が NULL、種類が 4 より大きい、有効なのにどれかの成分で下の色が上の色より大きいなら InvalidParameter。他は指定を替えて Ok @test(sake_gdiplus_core::attributes::calls::tests::color_keys_must_be_ordered)
pub fn set_image_attributes_color_keys(mut state: State<'_>, (attributes, kind, enable, low, high): (GpAttributes, EnumNumber, Bool32, Color, Color)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.attributes, attributes.0)? {
        return Ok(answer(status));
    }
    let key = ColorKey { low: low.0, high: high.0 };
    if kind.0 > LAST_TYPE || (enable.0 != 0 && !key.ordered()) {
        return Ok(answer(Status::InvalidParameter));
    }
    state.change(attributes, |held| held.set(kind.0, Change::Key((enable.0 != 0).then_some(key))))
}

/// `GdipSetImageAttributesWrapMode(属性, 塗り方, 外の色, clamp)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 属性が NULL なら InvalidParameter。他はどの番号も受けて指定を替え Ok。clamp は使わない @test(sake_gdiplus_core::attributes::calls::tests::color_keys_must_be_ordered)
pub fn set_image_attributes_wrap_mode(mut state: State<'_>, (attributes, mode, color, _clamp): (GpAttributes, EnumNumber, Color, Bool32)) -> Result<Answer, Halt> {
    state.change(attributes, |held| held.wrap = Some(Wrap { mode: mode.0, color: color.0 }))
}

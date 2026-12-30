//! 絵の筆の、塗り方と行列の関数。絵を持つ・手放す関数は絵の処理の側にある。

use sake_gdiplus_rules::brush::Texture;
use sake_winapi::args::{EnumNumber, GpBrush, GpMatrix};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_vector::real::Real;

use super::{State, change_kind, tell_kind, turning};

/// 塗り方の番号の最大 (WrapModeClamp)。
const CLAMP: u32 = 4;

/// `GdipGetTextureWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は塗り方の番号を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn get_texture_wrap_mode(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |texture: &Texture| [texture.wrap])
}

/// `GdipSetTextureWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は Ok。塗り方は、4 より大きければ変わらない @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn set_texture_wrap_mode(state: State<'_>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |texture: &mut Texture| {
        if wrap.0 <= CLAMP {
            texture.wrap = wrap.0;
        }
        Ok(())
    })
}

/// `GdipGetTextureTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn get_texture_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::give_turn::<Texture>(&mut state, handles)
}

/// `GdipSetTextureTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆か行列が NULL か逆の無い行列なら InvalidParameter、他は筆の行列を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn set_texture_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::set_turn::<Texture>(&mut state, handles, |_, by| *by)
}

/// `GdipMultiplyTextureTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: [`turning::multiply`] の答え @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn multiply_texture_transform(mut state: State<'_>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    turning::multiply::<Texture>(&mut state, args)
}

/// `GdipResetTextureTransform(筆)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は行列を恒等にして Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn reset_texture_transform(mut state: State<'_>, (brush,): (GpBrush,)) -> Result<Answer, Halt> {
    turning::straighten::<Texture>(&mut state, brush)
}

/// `GdipTranslateTextureTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は移動を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn translate_texture_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Texture>(&mut state, (brush, order), |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleTextureTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は倍率を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn scale_texture_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Texture>(&mut state, (brush, order), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipRotateTextureTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は回転を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_texture_brush_turns_and_wraps)
pub fn rotate_texture_transform(mut state: State<'_>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Texture>(&mut state, (brush, order), |matrix, order| matrix.rotated(angle, order))
}

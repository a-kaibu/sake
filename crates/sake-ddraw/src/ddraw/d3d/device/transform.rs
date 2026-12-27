//! IDirect3DDevice7 のビューポートと行列。

use super::*;

/// 単位行列の並び (種類 1 から 6。0 は使わないが単位で埋める)。
pub(in crate::ddraw) fn identity_transforms() -> [[u32; 16]; 7] {
    let mut transforms = [[0u32; 16]; 7];
    for slot in &mut transforms {
        slot[0] = 0x3F80_0000;
        slot[5] = 0x3F80_0000;
        slot[10] = 0x3F80_0000;
        slot[15] = 0x3F80_0000;
    }
    transforms
}

pub(in crate::ddraw) const E_INVALIDARG_VP: u32 = 0x8007_0057;

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: ビューポート (x・y・幅・高さ・minz・maxz) の 24 バイトを書く
///   (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetViewport";
    let viewport = device7(ctx.dll(), API, this.0)?.viewport;
    write_words(ctx, API, out.get(), &viewport)?;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: NULL なら E_INVALIDARG。x・y・幅・高さが描画先からはみ出す (幅・高さ 0 は入る) なら
///   E_INVALIDARG。さもなければビューポートを写す
///   (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_viewport(ctx: &mut Ctx<'_, '_, Ddraw>, (this, viewport): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetViewport";
    let _ = device7(ctx.dll(), API, this.0)?;
    if viewport.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values: [u32; 6] = read_words(ctx, API, viewport.get())?;
    let target = device7(ctx.dll(), API, this.0)?.surface;
    let plane = surface(ctx.dll(), API, target)?.plane;
    let [x, y, width, height, ..] = values;
    let fits = fits([x, y, width, height], sake_raster::geom::Size { width: plane.width(), height: plane.height() });
    if !fits {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    device7_mut(ctx.dll_mut(), API, this.0)?.viewport = values;
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、読めない入力なら `End`
/// - 後: 種類 1 から 6 なら行列を写す。どんな種類でも DD_OK (実機は未知の種類の書き込みを
///   拒まない — d3d7vp.golden の settr-99・settr-0・settr-256)
///   @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::SetTransform";
    let _ = device7(ctx.dll(), API, this.0)?;
    let values: [u32; 16] = read_words(ctx, API, matrix.get())?;
    if (1..=6).contains(&st.0)
        && let Some(slot) = device7_mut(ctx.dll_mut(), API, this.0)?.transforms.get_mut(usize::clamped(st.0))
    {
        *slot = values;
    }
    Ok(Reply::Return(DD_OK))
}

/// # 契約
/// - 拒む: オブジェクトが無いか IDirect3DDevice7 でなければ `End`、書けない出力先なら `End`
/// - 後: 種類 1 から 6 なら行列 (ビットそのまま — 正規化しない) を書いて DD_OK、それ以外の
///   種類なら E_INVALIDARG (d3d7vp.golden) @test(sake::guests d3d7vp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書き込みの途中で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::GetTransform";
    let _ = device7(ctx.dll(), API, this.0)?;
    if !(1..=6).contains(&st.0) {
        return Ok(Reply::Return(E_INVALIDARG_VP));
    }
    let values = *device7(ctx.dll(), API, this.0)?.transforms.get(usize::clamped(st.0)).ok_or(state("変換の種類の番号"))?;
    write_words(ctx, API, matrix.get(), &values)?;
    Ok(Reply::Return(DD_OK))
}

/// 種類 1 から 6 なら行列を 引数×現在 の積で更新して DD_OK (積は逐次に単精度で丸める —。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ValueType, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn multiply_transform(ctx: &mut Ctx<'_, '_, Ddraw>, (this, st, matrix): (ComObject, ValueType, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::MultiplyTransform";
    const E_INVALIDARG: u32 = 0x8007_0057;
    if matrix.get() == 0 {
        return Err(unsupported(API, DdrawCase::NullMatrix));
    }
    let _ = device7(ctx.dll(), API, this.0)?;
    if !(1..=6).contains(&st.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let arg: [u32; 16] = read_words(ctx, API, matrix.get())?;
    let dev = device7_mut(ctx.dll_mut(), API, this.0)?;
    let Some(cur) = dev.transforms.get_mut(usize::clamped(st.0)) else {
        return Ok(Reply::Return(E_INVALIDARG));
    };
    // 積は 引数×現在 — 各演算を単精度で丸めながら左から順に足す (実機: d3d7xform.golden。
    // 拡張精度の蓄積ではない — 16 要素全部が逐次丸めでだけ一致する)
    let current = *cur;
    *cur = mat_mul(&arg, &current);
    Ok(Reply::Return(DD_OK))
}

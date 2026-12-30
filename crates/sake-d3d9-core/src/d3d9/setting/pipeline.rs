//! 切り取りの面と結果・視野・切り取りの矩形・面の分け方・頂点の計算の場所・パレット・表示の濃さの表。
//!
//! 実機 (guest/d3d9param.golden): 値は確かめずに覚える。SetClipStatus だけはブロックの記録中も装置の値を変える (guest/d3d9block.golden)。
//! 表示の濃さの表は、作ったばかりの窓の装置では赤・緑・青のどれも番号そのまま (0 から 255) で、窓の装置の表は画面を変えない。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Bool32, ComObject, Flags, Index, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::fixed::{Plain, adopt, show};
use super::set_value;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, device_mut, read_words, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::sizes::RAMP;
use crate::d3d9::state::Key;
use crate::d3d9::surface::Viewport;

#[cfg(test)]
mod tests;

/// 据えられる切り取りの面の数 (D3DCAPS9 の MaxUserClipPlanes)。
const PLANES: u32 = 6;
/// パレットの色の数。
const COLORS: usize = 256;

/// 切り取りの矩形。
pub struct Scissor;

impl Plain for Scissor {
    fn key(_: u32) -> Key {
        Key::Scissor
    }
}

/// 視野。
pub struct ViewportKey;

impl Plain for ViewportKey {
    fn key(_: u32) -> Key {
        Key::Viewport
    }
}

/// 今のパレットの番号。
pub struct CurrentPalette;

impl Plain for CurrentPalette {
    fn key(_: u32) -> Key {
        Key::Palette
    }
}

/// IDirect3DDevice9::SetClipPlane の、答えと返すもの。
pub struct SetClipPlane;

impl Reclaiming for SetClipPlane {
    type Args = (ComObject, Index, Va);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetClipPlane。
    ///
    /// # 契約
    /// - 拒む: 装置でない、据えられる数を超える番号、読めない面なら止まる
    /// - 後: 面の式は渡した四語 @test(tests::planes_read_back)
    fn run(state: Calling<'_>, (this, index, plane): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if index.0 >= PLANES {
            return Err(refused(D3d9Case::PlaneIndex));
        }
        adopt::<4>(state, this.0, Key::Plane(index.0), plane)
    }
}

/// IDirect3DDevice9::GetClipPlane。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら止まる
/// - 後: 面の式 (据えていなければ 0)。6 番と 7 番も 0 で読める @test(tests::planes_read_back)
pub fn get_clip_plane(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let key = Key::Plane(index.0);
    if !key.known() {
        return Err(refused(D3d9Case::PlaneIndex));
    }
    show(state, this.0, key, out)
}

/// IDirect3DDevice9::SetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら止まる
/// - 後: 切り取りの結果は渡した二語。ブロックの記録中も装置の値が変わる @test(tests::the_clip_status_and_palettes_read_back)
pub fn set_clip_status(state: Calling<'_>, (this, status): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    let words = read_words(&mut guest, status)?;
    device_mut(objects, this.0)?.clip_status = words;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetClipStatus。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 切り取りの結果の二語 (設定していなければ 0 と 0xFFFFFFFF) @test(tests::the_clip_status_and_palettes_read_back)
pub fn get_clip_status(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let words = device(objects, this.0)?.clip_status;
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::SetViewport の、答えと返すもの。
pub struct SetViewport;

impl Reclaiming for SetViewport {
    type Args = (ComObject, Va);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetViewport。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読めない引数なら止まる
    /// - 後: 視野は渡した範囲で、浅い奥行きは [`Viewport::new`] が開く @test(tests::a_viewport_reads_back)
    fn run(state: Calling<'_>, (this, from): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        let words = Viewport::new(read_words(&mut guest, from)?).words();
        Ok((D3D_OK, set_value(objects, this.0, Key::Viewport, words.as_slice().into())?))
    }
}

/// IDirect3DDevice9::SetNPatchMode の、答えと返すもの。
pub struct SetNPatchMode;

impl Reclaiming for SetNPatchMode {
    type Args = (ComObject, SingleBits);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetNPatchMode。
    ///
    /// # 契約
    /// - 拒む: 装置でなければ止まる
    /// - 後: 面の分け方の細かさは渡した値のまま @test(tests::the_patch_mode_reads_back)
    fn run(state: Calling<'_>, (this, segments): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        Ok((D3D_OK, set_value(state.objects, this.0, Key::Patch, segments.0.into())?))
    }
}

/// IDirect3DDevice9::GetNPatchMode。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 今の細かさ (設定していなければ 0) を ST(0) で返す @test(tests::the_patch_mode_reads_back)
pub fn get_n_patch_mode(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::single(device(state.objects, this.0)?.state.word(Key::Patch).absent(Absent::Unset, 0)))
}

/// 装置 `this` の頂点の計算が GPU だけであることを確かめる。
///
/// # 契約
/// - 拒む: 装置でないか、D3DCREATE_HARDWARE_VERTEXPROCESSING の無い振る舞いの旗なら止まる
/// - 後: 頂点の計算を CPU へ替えられない装置 @test(tests::vertex_processing_stays_on_the_hardware)
fn require_hardware_vertices(state: &Calling<'_>, this: u32) -> Result<(), Halt> {
    if device(state.objects, this)?.hardware_vertices() { Ok(()) } else { Err(refused(D3d9Case::DeviceBehavior)) }
}

/// IDirect3DDevice9::SetSoftwareVertexProcessing。装置はいつも頂点をハードウェアで処理する振る舞いで作る。
///
/// # 契約
/// - 拒む: 装置でなければ止まる
/// - 後: 0 なら D3D_OK、他は INVALIDCALL @test(tests::vertex_processing_stays_on_the_hardware)
pub fn set_software_vertex_processing(state: Calling<'_>, (this, software): (ComObject, Bool32)) -> Result<Answer, Halt> {
    require_hardware_vertices(&state, this.0)?;
    Ok(Answer::new(if software.0 == 0 { D3D_OK } else { INVALIDCALL }))
}

/// IDirect3DDevice9::GetSoftwareVertexProcessing。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない振る舞いの装置なら止まる
/// - 後: 0 @test(tests::vertex_processing_stays_on_the_hardware)
pub fn get_software_vertex_processing(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    require_hardware_vertices(&state, this.0)?;
    Ok(Answer::new(0))
}

/// IDirect3DDevice9::SetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、読めない色なら止まる
/// - 後: 番号のパレットは渡した 256 色のまま @test(tests::the_clip_status_and_palettes_read_back)
pub fn set_palette_entries(state: Calling<'_>, (this, index, entries): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    let colors: [u32; COLORS] = read_words(&mut guest, entries)?;
    device_mut(objects, this.0)?.palettes.insert(index.0, Box::new(colors));
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::GetPaletteEntries。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 据えた 256 色を書いて D3D_OK。色を据えていない番号ならアクセス違反の例外 @test(tests::the_clip_status_and_palettes_read_back)
pub fn get_palette_entries(state: Calling<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let Some(colors) = device(objects, this.0)?.palettes.get(&index.0) else {
        // 実機の d3d9.dll は、色を据えていない番号の表を読むとアクセス違反を起こす。
        guest.read::<4>(Va::new(0))?;
        return Err(Halt::Broken(Broken::State("番地 0 が読めた")));
    };
    write_words(&mut guest, out, &colors[..])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice9::SetCurrentTexturePalette の、答えと返すもの。
pub struct SetCurrentTexturePalette;

impl Reclaiming for SetCurrentTexturePalette {
    type Args = (ComObject, Index);
    type State<'a> = Calling<'a>;

    /// IDirect3DDevice9::SetCurrentTexturePalette。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、色を決めていない番号 (実機ではプロセスが落ちる) なら止まる
    /// - 後: 今のパレットは `index` 番 @test(tests::the_clip_status_and_palettes_read_back)
    fn run(state: Calling<'_>, (this, index): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        if !device(state.objects, this.0)?.palettes.contains_key(&index.0) {
            return Err(refused(D3d9Case::PaletteUnset));
        }
        Ok((D3D_OK, set_value(state.objects, this.0, Key::Palette, index.0.into())?))
    }
}

/// IDirect3DDevice9::SetGammaRamp。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、読めない表なら止まる
/// - 後: 表を覚えて 0 @test(tests::a_gamma_ramp_reads_back)
pub fn set_gamma_ramp(state: Calling<'_>, (this, chain, _flags, ramp): (ComObject, Index, Flags, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    device(objects, this.0)?;
    if chain.0 != 0 {
        return Err(refused(D3d9Case::BackBufferIndex));
    }
    let words: [u32; RAMP] = read_words(&mut guest, ramp)?;
    device_mut(objects, this.0)?.gamma = words.into();
    Ok(Answer::new(0))
}

/// IDirect3DDevice9::GetGammaRamp。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、書けない出力先なら止まる
/// - 後: 覚えた表を書いて 0 @test(tests::a_gamma_ramp_reads_back)
pub fn get_gamma_ramp(state: Calling<'_>, (this, chain, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    if chain.0 != 0 {
        return Err(refused(D3d9Case::BackBufferIndex));
    }
    write_words(&mut guest, out, &device(objects, this.0)?.gamma[..])?;
    Ok(Answer::new(0))
}

//! パレットの方法。

use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{D3d8Case, Deviced, Fixed, Devices, device, give, read_words, refused, set, write_words};
use crate::common::D3D_OK;

/// IDirect3DDevice8::SetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、読めないパレットなら止まる
/// - 後: パレットを覚えて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::palettes_come_back)
pub fn set_palette_entries<K: Deviced>(state: Devices<'_, K>, (this, index, entries): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let words: [u32; 256] = read_words(&mut guest, entries)?;
    device.palettes.insert(index.0, words.to_vec());
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::GetPaletteEntries。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、据えていないパレット (実機は落ちる)、書けない出力先なら止まる
/// - 後: パレットを書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::palettes_come_back)
pub fn get_palette_entries<K: Deviced>(state: Devices<'_, K>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let entries = device.palettes.get(&index.0).ok_or_else(|| refused(D3d8Case::PaletteUnset))?;
    write_words(&mut guest, out, entries)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でなければ止まる
/// - 後: 番号を据えて D3D_OK (パレットを据えていない番号も) @test(sake_d3d9_core::d3d8::fixed::tests::palettes_come_back)
pub fn set_current_texture_palette<K: Deviced>(state: Devices<'_, K>, (this, index): (ComObject, Index)) -> Result<Answer, Halt> {
    Ok(set(device(state.objects, this)?.state, Fixed::Palette, vec![index.0]))
}

/// IDirect3DDevice8::GetCurrentTexturePalette。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 番号 (初めは 0xffff) を書いて D3D_OK @test(sake_d3d9_core::d3d8::fixed::tests::palettes_come_back)
pub fn get_current_texture_palette<K: Deviced>(state: Devices<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    give(state, this, Fixed::Palette, out)
}

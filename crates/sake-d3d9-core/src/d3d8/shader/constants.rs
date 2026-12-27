//! シェーダーの定数の方法。

use core::ops::Range;

use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{D3d8Case, Deviced, Devices, Fixed, device, refused, write_words};
use crate::common::D3D_OK;
use crate::d3d8::address::Registers;
use crate::d3d8::shading::VERTEX_CONSTANTS;

/// 頂点シェーダーの定数の並び。
const VERTEX_BANK: Bank = Bank { key: Fixed::VertexConstant, count: VERTEX_CONSTANTS };

/// 画素シェーダーの定数の並び。
const PIXEL_BANK: Bank = Bank { key: Fixed::PixelConstant, count: 8 };

/// シェーダーの定数の並び。
struct Bank {
    /// 番号の値の置き場所。
    key: fn(u32) -> Fixed,
    /// 定数の数。
    count: u32,
}

impl Bank {
    /// `first` から `count` 個の定数の番号。
    ///
    /// # 契約
    /// - 拒む: 数を越える番号なら止まる
    /// - 後: 番号の範囲と、そのバイト数 @test(super::tests::constants_come_back)
    fn registers(&self, first: Index, count: DataLength) -> Result<(Range<u32>, usize), Halt> {
        let asked = Registers { first: first.0, count: count.0, limit: self.count };
        let range = asked.range().ok_or_else(|| refused(D3d8Case::ConstantIndex))?;
        Ok((range, asked.bytes()))
    }
}

/// 定数 `first` から `count` 個を `data` から読んで据える。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、読めない引数なら止まる
/// - 後: 据えて D3D_OK @test(super::tests::constants_come_back)
fn set_constants<K: Deviced>(state: Devices<'_, K>, this: ComObject, bank: &Bank, (first, data, count): (Index, Va, DataLength)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let (range, len) = bank.registers(first, count)?;
    let mut bytes = vec![0; len];
    guest.read_into(data, &mut bytes).map_err(|_| refused(D3d8Case::UnreadableArgs))?;
    for (register, value) in range.zip(bytes.as_chunks::<16>().0) {
        let words = value.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        device.state.set_fixed((bank.key)(register), words);
    }
    Ok(Answer::new(D3D_OK))
}

/// 定数 `first` から `count` 個を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、書けない出力先なら止まる
/// - 後: 書いて D3D_OK @test(super::tests::constants_come_back)
fn give_constants<K: Deviced>(state: Devices<'_, K>, this: ComObject, bank: &Bank, (first, out, count): (Index, Va, DataLength)) -> Result<Answer, Halt> {
    let Devices { objects, mut guest } = state;
    let device = device(objects, this)?;
    let (range, _) = bank.registers(first, count)?;
    let words: Vec<u32> = range.flat_map(|register| (0..4).map(move |at| (register, at))).map(|(register, at)| device.state.word((bank.key)(register).into(), at)).collect();
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DDevice8::SetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、読めない引数なら止まる
/// - 後: 定数を据えて D3D_OK @test(super::tests::constants_come_back)
pub fn set_vertex_shader_constant<K: Deviced>(state: Devices<'_, K>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    set_constants(state, this, &VERTEX_BANK, (first, data, count))
}

/// IDirect3DDevice8::GetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、書けない出力先なら止まる
/// - 後: 定数を書いて D3D_OK @test(super::tests::constants_come_back)
pub fn get_vertex_shader_constant<K: Deviced>(state: Devices<'_, K>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    give_constants(state, this, &VERTEX_BANK, (first, out, count))
}

/// IDirect3DDevice8::SetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、読めない引数なら止まる
/// - 後: 定数を据えて D3D_OK @test(super::tests::constants_come_back)
pub fn set_pixel_shader_constant<K: Deviced>(state: Devices<'_, K>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    set_constants(state, this, &PIXEL_BANK, (first, data, count))
}

/// IDirect3DDevice8::GetPixelShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、8 を越える番号、書けない出力先なら止まる
/// - 後: 定数を書いて D3D_OK @test(super::tests::constants_come_back)
pub fn get_pixel_shader_constant<K: Deviced>(state: Devices<'_, K>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    give_constants(state, this, &PIXEL_BANK, (first, out, count))
}

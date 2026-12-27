//! シェーダーの定数の置き場と、その読み書き。

use super::*;

/// 頂点シェーダーの定数の並び。
const VERTEX_BANK: Bank = Bank { key: Key::VertexConstant, count: VERTEX_CONSTANTS };

/// 画素シェーダーの定数の並び。
pub(super) const PIXEL_BANK: Bank = Bank { key: Key::PixelConstant, count: 8 };

/// シェーダーの定数の並び。
pub(super) struct Bank {
    /// 番号の値の置き場所。
    key: fn(u32) -> Key,
    /// 定数の数。
    count: u32,
}

/// 定数 `first` から `count` 個を `data` から読んで据える。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、読めない引数なら `api` の `End`
/// - 後: 据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &Bank, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_constants(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, bank: &Bank, (first, data, count): (u32, u32, u32)) -> Result<Reply, End> {
    ctx.dll().device(api, this)?;
    let asked = Registers { first, count, limit: bank.count };
    let range = asked.range().ok_or(unsupported(api, D3d8Case::ConstantIndex))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(data), asked.bytes()).or_unsupported(api, D3d8Case::UnreadableArgs)?;
    for (register, value) in range.zip(bytes.as_chunks::<16>().0) {
        let words = value.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        set_value(ctx, api, this, (bank.key)(register), words)?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 定数 `first` から `count` 個を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でない、数を越える番号、書けない出力先なら `api` の `End`
/// - 後: 書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, &Bank, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn give_constants(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, bank: &Bank, (first, out, count): (u32, u32, u32)) -> Result<Reply, End> {
    let state = &ctx.dll().device(api, this)?.state;
    let asked = Registers { first, count, limit: bank.count };
    let range = asked.range().ok_or(unsupported(api, D3d8Case::ConstantIndex))?;
    let mut words = Vec::new();
    for register in range {
        for at in 0..4 {
            words.push(state.word((bank.key)(register), at));
        }
    }
    put_words(ctx, api, out, &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::SetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、読めない引数なら `End`
/// - 後: 定数を据えて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで据えて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn set_vertex_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, data, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::SetVertexShaderConstant";
    set_constants(ctx, API, this.0, &VERTEX_BANK, (first.0, data.get(), count.0))
}

/// IDirect3DDevice8::GetVertexShaderConstant。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、96 を越える番号、書けない出力先なら `End`
/// - 後: 定数を書いて D3D_OK @test(sake::guests d3d8state::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3d8) fn get_vertex_shader_constant(ctx: &mut Ctx<'_, '_, D3d8>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetVertexShaderConstant";
    give_constants(ctx, API, this.0, &VERTEX_BANK, (first.0, out.get(), count.0))
}

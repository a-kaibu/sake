//! シェーダーの定数: 頂点と画素の、浮動小数点・整数・真偽。
//!
//! 実機 (guest/d3d9param.golden): 値は語のまま覚え、読むと同じ語が返る。番号の範囲が一つでも外なら何も変えず、何も書かず
//! D3DERR_INVALIDCALL。

use sake::win::args::{ComObject, DataLength, Index};
use super::image::put_words;
use super::state::{Key, set_value};
use super::{D3D_OK, D3d9, INVALIDCALL};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;

/// 定数の一つの並び。
#[derive(Clone, Copy, Debug)]
struct Bank {
    /// 番号の定数の状態。
    key: fn(u32) -> Key,
    /// 定数の数。
    count: u32,
    /// 一つの定数の語の数。
    width: u32,
}

/// 頂点シェーダーの浮動小数点の定数。
const VERTEX_FLOATS: Bank = Bank { key: Key::VertexFloat, count: 256, width: 4 };
/// 頂点シェーダーの整数の定数。
const VERTEX_INTS: Bank = Bank { key: Key::VertexInt, count: 16, width: 4 };
/// 頂点シェーダーの真偽の定数。
const VERTEX_BOOLS: Bank = Bank { key: Key::VertexBool, count: 16, width: 1 };
/// 画素シェーダーの浮動小数点の定数。
const PIXEL_FLOATS: Bank = Bank { key: Key::PixelFloat, count: 224, width: 4 };
/// 画素シェーダーの整数の定数。
const PIXEL_INTS: Bank = Bank { key: Key::PixelInt, count: 16, width: 4 };
/// 画素シェーダーの真偽の定数。
const PIXEL_BOOLS: Bank = Bank { key: Key::PixelBool, count: 16, width: 1 };

impl Bank {
    /// `first` 番からの `count` 個の番号の終わり。
    ///
    /// # 契約
    /// - 拒む: 範囲が並びの外へ出れば `None`
    /// - 後: 終わりの番号 (含まない) @test(sake::guests d3d9param::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    fn end(self, first: u32, count: u32) -> Option<u32> {
        first.checked_add(count).filter(|end| *end <= self.count)
    }
}

/// 並び `bank` の `first` 番からの `count` 個を、`from` の語にする。
///
/// # 契約
/// - 拒む: 装置でないか、読めない引数なら `api` の `End`
/// - 後: 範囲の定数は渡した語で D3D_OK。並びの外へ出る範囲は何も変えず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Bank, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, bank: Bank, (this, first, from, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    ctx.dll().device(api, this.0)?;
    let Some(end) = bank.end(first.0, count.0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let bytes = abi::read_vec(ctx.process(), ctx.env(), from, host_len(count.0.saturating_mul(bank.width).saturating_mul(4))).or_unsupported(api, D3d9Case::UnreadableArgs)?;
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    for (index, value) in (first.0..end).zip(words.chunks_exact(host_len(bank.width))) {
        set_value(ctx, api, this.0, (bank.key)(index), value.into())?;
    }
    Ok(Reply::Return(D3D_OK))
}

/// 並び `bank` の `first` 番からの `count` 個の語を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `api` の `End`
/// - 後: 範囲の定数の語 (設定していなければ 0) を書いて D3D_OK。並びの外へ出る範囲は何も書かず INVALIDCALL @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, Bank, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, bank: Bank, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    let state = &ctx.dll().device(api, this.0)?.state;
    let Some(end) = bank.end(first.0, count.0) else {
        return Ok(Reply::Return(INVALIDCALL));
    };
    let mut words = Vec::with_capacity(host_len(count.0.saturating_mul(bank.width)));
    for index in first.0..end {
        words.extend_from_slice(state.value((bank.key)(index)).ok_or(sake::win::state("初めの値の無い定数の番号"))?);
    }
    put_words(ctx, api, out.get(), &words)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::SetVertexShaderConstantF。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が頂点シェーダーの浮動小数点の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader_constant_f(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetVertexShaderConstantF", VERTEX_FLOATS, args)
}

/// IDirect3DDevice9::GetVertexShaderConstantF。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 頂点シェーダーの浮動小数点の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_constant_f(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetVertexShaderConstantF", VERTEX_FLOATS, args)
}

/// IDirect3DDevice9::SetVertexShaderConstantI。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が頂点シェーダーの整数の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader_constant_i(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetVertexShaderConstantI", VERTEX_INTS, args)
}

/// IDirect3DDevice9::GetVertexShaderConstantI。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 頂点シェーダーの整数の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_constant_i(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetVertexShaderConstantI", VERTEX_INTS, args)
}

/// IDirect3DDevice9::SetVertexShaderConstantB。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が頂点シェーダーの真偽の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_vertex_shader_constant_b(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetVertexShaderConstantB", VERTEX_BOOLS, args)
}

/// IDirect3DDevice9::GetVertexShaderConstantB。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 頂点シェーダーの真偽の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_vertex_shader_constant_b(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetVertexShaderConstantB", VERTEX_BOOLS, args)
}

/// IDirect3DDevice9::SetPixelShaderConstantF。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が画素シェーダーの浮動小数点の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader_constant_f(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetPixelShaderConstantF", PIXEL_FLOATS, args)
}

/// IDirect3DDevice9::GetPixelShaderConstantF。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 画素シェーダーの浮動小数点の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader_constant_f(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetPixelShaderConstantF", PIXEL_FLOATS, args)
}

/// IDirect3DDevice9::SetPixelShaderConstantI。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が画素シェーダーの整数の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader_constant_i(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetPixelShaderConstantI", PIXEL_INTS, args)
}

/// IDirect3DDevice9::GetPixelShaderConstantI。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 画素シェーダーの整数の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader_constant_i(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetPixelShaderConstantI", PIXEL_INTS, args)
}

/// IDirect3DDevice9::SetPixelShaderConstantB。
///
/// # 契約
/// - 拒む: [`set`] が拒めば `End`
/// - 後: 渡した語が画素シェーダーの真偽の定数になる ([`set`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を置いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_pixel_shader_constant_b(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    set(ctx, "IDirect3DDevice9::SetPixelShaderConstantB", PIXEL_BOOLS, args)
}

/// IDirect3DDevice9::GetPixelShaderConstantB。
///
/// # 契約
/// - 拒む: [`get`] が拒めば `End`
/// - 後: 画素シェーダーの真偽の定数を書く ([`get`]) @test(sake::guests d3d9param::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_pixel_shader_constant_b(ctx: &mut Ctx<'_, '_, D3d9>, args: (ComObject, Index, Va, DataLength)) -> Result<Reply, End> {
    get(ctx, "IDirect3DDevice9::GetPixelShaderConstantB", PIXEL_BOOLS, args)
}

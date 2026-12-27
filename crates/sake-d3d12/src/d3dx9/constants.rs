//! D3DXGetShaderConstantTable と ID3DXConstantTable の問い合わせ。定数の表の読み方と引き方は
//! [`sake_d3dx9_core::constants`] にある。
//!
//! 表は本体 (`CTAB` の後ろ) の写しをゲストのヒープに持ち、呼ばれるたびに読み直す。ハンドルは表ごとに取ったブロックの中の番地で、
//! 他の値は名前の文字列として引く (guest/d3dxconst.golden)。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake::win::state;
use sake_d3dx9_core::constants::{self as rules, Refusal, Table};
use sake_d3dx9_core::shader::{self, Refusal as Unread};
use sake_num::len32;
use sake_save::Save;

use super::shader::{Stop, load};
use super::{D3dx9, cases::D3dx9Case};

mod query;
pub(super) mod set;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3dx9, "D3DXGetShaderConstantTable", get_table),
];

/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// GetSamplerIndex がサンプラーでない定数に返す値。
const NO_SAMPLER: u32 = u32::MAX;
/// IID_ID3DXConstantTable。
const IID_TABLE: [u8; 16] = guid(0xAB3C758F_093E_4356_B762_4DB18F1B3A01);
/// 名前の長さの上限。
const LONGEST: usize = 1 << 16;

/// 一つの定数の表。
#[derive(Clone, Copy, Debug, Save)]
pub struct ConstantTable {
    /// 本体の写しを置いたブロック。
    #[save(1)]
    buffer: u32,
    /// 本体のバイト数。
    #[save(2)]
    size: u32,
    /// ハンドルの番地を取るブロック。
    #[save(3)]
    handles: u32,
    /// ハンドルを持つ定数の数。
    #[save(4)]
    count: u32,
}

/// 仮想関数の並びは d3dx9shader.h の宣言の順。
pub(in crate::d3dx9) static ID3DXCONSTANTTABLE: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXConstantTable",
    slots: &[
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::QueryInterface", query_interface)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::AddRef", add_ref)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::Release", release)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetBufferPointer", get_buffer_pointer)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetBufferSize", get_buffer_size)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetDesc", query::get_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantDesc", query::get_constant_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetSamplerIndex", query::get_sampler_index)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstant", query::get_constant)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantByName", query::get_constant_by_name)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantElement", query::get_constant_element)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetDefaults", set::methods::set_defaults)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetValue", set::methods::set_value)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBool", set::methods::set_bool)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBoolArray", set::methods::set_bool_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetInt", set::methods::set_int)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetIntArray", set::methods::set_int_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloat", set::methods::set_float)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloatArray", set::methods::set_float_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVector", set::methods::set_vector)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVectorArray", set::methods::set_vector_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrix", set::methods::set_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixArray", set::methods::set_matrix_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixPointerArray", set::methods::set_matrix_pointer_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTranspose", set::methods::set_matrix_transpose)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposeArray", set::methods::set_matrix_transpose_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposePointerArray", set::methods::set_matrix_transpose_pointer_array)),
    ],
};

/// 出力先 `out` に語 `word` を書く。
fn put(ctx: &mut Ctx<'_, '_, D3dx9>, out: Va, word: u32) -> Result<Result<(), Reply>, End> {
    ctx.write_or_raise(out, &word.to_le_bytes())
}

/// D3DXGetShaderConstantTable。
///
/// # 契約
/// - 拒む: 読めないコードと書けない出力先は access violation。読む数の上限を超える表なら `End`
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。他は出力先に NULL を書き、NULL のコードは D3DERR_INVALIDCALL、シェーダーでない版は S_OK、表の無いコードと壊れた表は D3DXERR_INVALIDDATA。読めた表は新しい ID3DXConstantTable を書いて S_OK @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Va, Va)) -> Result<Reply, End>)]
fn get_table(ctx: &mut Ctx<'_, '_, D3dx9>, (code, out): (Va, Va)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    if let Err(reply) = put(ctx, out, 0)? {
        return Ok(reply);
    }
    if code.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let words = match load(ctx, code) {
        Ok(words) => words,
        Err(Stop::Answer(reply)) => return Ok(reply),
        Err(Stop::End(end)) => return Err(end),
    };
    let (at, size) = match shader::comment(&words, shader::CONSTANT_TABLE) {
        Ok(Some(found)) => found,
        Ok(None) => return Ok(Reply::Return(INVALIDDATA)),
        Err(Unread::NotShader) => return Ok(Reply::Return(S_OK)),
        Err(Unread::Unmeasured) => return Err(unsupported("D3DXGetShaderConstantTable", D3dx9Case::UnmeasuredShader)),
    };
    let body: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).skip(host_len(at)).take(host_len(size)).collect();
    let parsed = match rules::read(&body) {
        Ok(parsed) => parsed,
        Err(Refusal::Broken) => return Ok(Reply::Return(INVALIDDATA)),
        Err(Refusal::TooLarge) => return Err(unsupported("D3DXGetShaderConstantTable", D3dx9Case::UnmeasuredShader)),
    };
    let full = End::Limit(kome::Resource::BackingBytes);
    let count = len32(parsed.constants.len()).ok_or(state("定数の数"))?;
    let buffer = ctx.heap_alloc(size)?.ok_or(full.clone())?;
    let handles = ctx.heap_alloc(count)?.ok_or(full)?;
    if let Err(reply) = ctx.write_or_raise(Va::new(buffer), &body)? {
        return Ok(reply);
    }
    let addr = ctx.com_object(&ID3DXCONSTANTTABLE)?;
    ctx.dll_mut().constant_tables.counted_insert(addr, ConstantTable { buffer, size, handles, count });
    Ok(match put(ctx, out, addr)? {
        Ok(()) => Reply::Return(S_OK),
        Err(reply) => reply,
    })
}

/// `this` の表。
fn found(ctx: &Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject) -> Result<ConstantTable, End> {
    ctx.dll().constant_tables.counted_value(this.0).ok_or(unsupported(api, D3dx9Case::NotConstantTable))
}

/// 読み直した表。
struct Read {
    at: ConstantTable,
    body: Vec<u8>,
    table: Table,
}

/// `this` の表の本体を読み直す。
fn opened(ctx: &mut Ctx<'_, '_, D3dx9>, api: &'static str, this: ComObject) -> Result<Result<Read, Reply>, End> {
    let at = found(ctx, api, this)?;
    let body = match ctx.read_vec_or_raise(Va::new(at.buffer), host_len(at.size))? {
        Ok(body) => body,
        Err(reply) => return Ok(Err(reply)),
    };
    let table = rules::read(&body).map_err(|_| unsupported(api, D3dx9Case::UnmeasuredShader))?;
    Ok(Ok(Read { at, body, table }))
}

/// ID3DXConstantTable::QueryInterface。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXConstantTable は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, D3dx9>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    found(ctx, "ID3DXConstantTable::QueryInterface", this)?;
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let known = wanted == IID_IUNKNOWN || wanted == IID_TABLE;
    if known {
        ctx.dll_mut().constant_tables.counted_add(this.0)?;
    }
    Ok(match put(ctx, out, if known { this.0 } else { 0 })? {
        Ok(()) => Reply::Return(if known { S_OK } else { E_NOINTERFACE }),
        Err(reply) => reply,
    })
}

/// ID3DXConstantTable::AddRef。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    found(ctx, "ID3DXConstantTable::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().constant_tables.counted_add(this.0)?))
}

/// ID3DXConstantTable::Release。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 ならブロックと区画を空ける @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    found(ctx, "ID3DXConstantTable::Release", this)?;
    let (left, last) = ctx.dll_mut().constant_tables.counted_release(this.0)?;
    if let Some(table) = last {
        ctx.heap_return(table.buffer, "ID3DXConstantTable の本体のブロック")?;
        ctx.heap_return(table.handles, "ID3DXConstantTable のハンドルのブロック")?;
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(left))
}

/// ID3DXConstantTable::GetBufferPointer。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 本体の写しの番地 @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn get_buffer_pointer(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(found(ctx, "ID3DXConstantTable::GetBufferPointer", this)?.buffer))
}

/// ID3DXConstantTable::GetBufferSize。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 本体のバイト数 @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn get_buffer_size(ctx: &mut Ctx<'_, '_, D3dx9>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(found(ctx, "ID3DXConstantTable::GetBufferSize", this)?.size))
}

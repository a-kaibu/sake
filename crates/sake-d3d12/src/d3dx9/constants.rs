//! D3DXGetShaderConstantTable と ID3DXConstantTable の問い合わせ。定数の表の読み方と引き方は
//! [`sake_d3dx9_core::constants`] にある。
//!
//! 表は本体 (`CTAB` の後ろ) の写しをゲストのヒープに持ち、呼ばれるたびに読み直す。ハンドルは表ごとに取ったブロックの中の番地で、
//! 他の値は名前の文字列として引く (guest/d3dxconst.golden)。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Index};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake::win::state;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::constants::{self as rules, Handles, Refusal, Table};
use sake_d3dx9_core::shader::{self, Refusal as Unread};
use sake_num::{Absent, OrAbsent, len32};
use sake_save::Save;

use super::shader::{Stop, load};
use super::{D3dx9, cases::D3dx9Case, needs};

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
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetDesc", get_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantDesc", get_constant_desc)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetSamplerIndex", get_sampler_index)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstant", get_constant)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantByName", get_constant_by_name)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::GetConstantElement", get_constant_element)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetDefaults", set::set_defaults)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetValue", set::set_value)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBool", set::set_bool)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetBoolArray", set::set_bool_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetInt", set::set_int)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetIntArray", set::set_int_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloat", set::set_float)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetFloatArray", set::set_float_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVector", set::set_vector)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetVectorArray", set::set_vector_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrix", set::set_matrix)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixArray", set::set_matrix_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixPointerArray", set::set_matrix_pointer_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTranspose", set::set_matrix_transpose)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposeArray", set::set_matrix_transpose_array)),
        Slot::Api(api!(D3dx9, "ID3DXConstantTable::SetMatrixTransposePointerArray", set::set_matrix_transpose_pointer_array)),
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

/// ゲストの番地 `text` の名前を読む。
fn label(ctx: &mut Ctx<'_, '_, D3dx9>, text: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    let read = abi::read_c_string(ctx.process(), ctx.env(), text, LONGEST).or_raise(ctx.at())?;
    Ok(read.map(|read| read.absent(Absent::NotFound, Vec::new())))
}

/// ハンドルか名前の文字列 `handle` の定数。NULL とどれでもない値は `None`。
fn resolved(ctx: &mut Ctx<'_, '_, D3dx9>, read: &Read, handle: Va) -> Result<Result<Option<usize>, Reply>, End> {
    if handle.get() == 0 {
        return Ok(Ok(None));
    }
    if let Some(number) = (Handles { first: read.at.handles, count: read.at.count }).number(handle.get()) {
        return Ok(Ok(Some(number)));
    }
    let path = match label(ctx, handle)? {
        Ok(path) => path,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(searched(read, None, &path)?))
}

/// 名前の道筋で引く。
fn searched(read: &Read, parent: Option<usize>, path: &[u8]) -> Result<Option<usize>, End> {
    read.table.find(&read.body, parent, path).map_err(|_| unsupported("ID3DXConstantTable の名前", D3dx9Case::UnmeasuredConstantName))
}

/// 定数 `number` のハンドル。無ければ NULL。
fn handle_of(read: &Read, number: Option<usize>) -> Result<u32, End> {
    let Some(number) = number else { return Ok(0) };
    let number = len32(number).ok_or(state("定数の番号"))?;
    Stride { base: read.at.handles, step: 1 }.checked(number).ok_or(state("定数のハンドル"))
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

/// ID3DXConstantTable::GetDesc。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。書けない出力先は access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。他は作った道具の名前、版、定数の数を書いて S_OK @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_desc(ctx: &mut Ctx<'_, '_, D3dx9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetDesc", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let creator = Stride { base: read.at.buffer, step: 1 }.at(read.table.creator);
    let count = len32(read.table.top.len()).ok_or(state("定数の数"))?;
    needs::answered(ctx, out, &[creator, read.table.version, count])
}

/// ID3DXConstantTable::GetConstantDesc。配列も一つの定数として一つ書く。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。読めない名前と書けない出力先は access violation
/// - 後: 定数でないハンドルは何も書かず D3DERR_INVALIDCALL。他は D3DXCONSTANT_DESC と個数 1 を、NULL でない出力先に書いて S_OK @test(sake::guests d3dxconst::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 説明を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
fn get_constant_desc(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle, out, count): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetConstantDesc", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let number = match resolved(ctx, &read, handle)? {
        Ok(number) => number,
        Err(reply) => return Ok(reply),
    };
    let Some(constant) = number.and_then(|number| read.table.constants.get(number)) else { return Ok(Reply::Return(INVALIDCALL)) };
    if out.get() != 0 {
        let words = constant.described(read.at.buffer);
        if let reply @ Reply::Raise(_) = needs::answered(ctx, out, &words)? {
            return Ok(reply);
        }
    }
    if count.get() != 0
        && let Err(reply) = put(ctx, count, 1)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(S_OK))
}

/// ID3DXConstantTable::GetSamplerIndex。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。読めない名前は access violation
/// - 後: サンプラーの定数は初めのレジスタ、他と定数でないハンドルは -1 @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_sampler_index(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle): (ComObject, Va)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetSamplerIndex", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    Ok(match resolved(ctx, &read, handle)? {
        Ok(number) => {
            let sampler = number.and_then(|number| read.table.constants.get(number)).filter(|constant| constant.set == rules::SAMPLER_SET);
            Reply::Return(sampler.map(|constant| constant.index).absent(Absent::NotFound, NO_SAMPLER))
        }
        Err(reply) => reply,
    })
}

/// ID3DXConstantTable::GetConstant。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。読めない名前は access violation
/// - 後: NULL の親は表の定数、他は構造体の欄。無ければ NULL @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Index)) -> Result<Reply, End>)]
fn get_constant(ctx: &mut Ctx<'_, '_, D3dx9>, (this, parent, number): (ComObject, Va, Index)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetConstant", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let child = match resolved(ctx, &read, parent)? {
        Ok(Some(parent)) => read.table.child(Some(parent), number.0),
        Ok(None) if parent.get() == 0 => read.table.child(None, number.0),
        Ok(None) => None,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(handle_of(&read, child)?))
}

/// ID3DXConstantTable::GetConstantByName。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。読めない名前 (NULL を含む) は access violation
/// - 後: 親 (NULL は表) から名前の道筋で引いた定数。無ければ NULL @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn get_constant_by_name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, parent, name): (ComObject, Va, Va)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetConstantByName", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let from = match resolved(ctx, &read, parent)? {
        Ok(Some(parent)) => Some(Some(parent)),
        Ok(None) => (parent.get() == 0).then_some(None),
        Err(reply) => return Ok(reply),
    };
    let path = match label(ctx, name)? {
        Ok(path) => path,
        Err(reply) => return Ok(reply),
    };
    let child = match from {
        Some(from) => searched(&read, from, &path)?,
        None => None,
    };
    Ok(Reply::Return(handle_of(&read, child)?))
}

/// ID3DXConstantTable::GetConstantElement。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。読めない名前は access violation
/// - 後: 配列の要素。配列でない定数の 0 番目はそれ自身。無ければ NULL @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Index)) -> Result<Reply, End>)]
fn get_constant_element(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle, number): (ComObject, Va, Index)) -> Result<Reply, End> {
    let read = match opened(ctx, "ID3DXConstantTable::GetConstantElement", this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let item = match resolved(ctx, &read, handle)? {
        Ok(at) => at.and_then(|at| read.table.item(at, number.0)),
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Return(handle_of(&read, item)?))
}

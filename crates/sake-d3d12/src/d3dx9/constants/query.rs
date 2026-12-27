//! ID3DXConstantTable の定数の形とハンドルの問い合わせ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Index};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::constants::{self as rules, Handles};
use sake_num::{Absent, OrAbsent, len32};

use super::super::{D3dx9, cases::D3dx9Case, needs};
use super::{INVALIDCALL, LONGEST, NO_SAMPLER, Read, opened, put};

/// ゲストの番地 `text` の名前を読む。
fn label(ctx: &mut Ctx<'_, '_, D3dx9>, text: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    let read = abi::read_c_string(ctx.process(), ctx.env(), text, LONGEST).or_raise(ctx.at())?;
    Ok(read.map(|read| read.absent(Absent::NotFound, Vec::new())))
}

/// ハンドルか名前の文字列 `handle` の定数。NULL とどれでもない値は `None`。
pub(super) fn resolved(ctx: &mut Ctx<'_, '_, D3dx9>, read: &Read, handle: Va) -> Result<Result<Option<usize>, Reply>, End> {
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

/// ID3DXConstantTable::GetDesc。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`。書けない出力先は access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。他は作った道具の名前、版、定数の数を書いて S_OK @test(sake::guests d3dxconst::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_desc(ctx: &mut Ctx<'_, '_, D3dx9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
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
pub(super) fn get_constant_desc(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle, out, count): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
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
pub(super) fn get_sampler_index(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle): (ComObject, Va)) -> Result<Reply, End> {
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
pub(super) fn get_constant(ctx: &mut Ctx<'_, '_, D3dx9>, (this, parent, number): (ComObject, Va, Index)) -> Result<Reply, End> {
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
pub(super) fn get_constant_by_name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, parent, name): (ComObject, Va, Va)) -> Result<Reply, End> {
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
pub(super) fn get_constant_element(ctx: &mut Ctx<'_, '_, D3dx9>, (this, handle, number): (ComObject, Va, Index)) -> Result<Reply, End> {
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

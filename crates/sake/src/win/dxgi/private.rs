//! オブジェクトに付けるデータ (SetPrivateData・GetPrivateData)。
//!
//! 実機 (guest/d3d11make.golden・d3d11swap.golden): データはオブジェクトに一つで、どの面から付けても同じ。

use std::collections::BTreeMap;

use super::object::put;
use super::{Dxgi, MORE_DATA, NOT_FOUND, S_FALSE};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::DxgiCase;
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;

/// 名前 (GUID) から付けたデータへ。
#[derive(Debug, Default)]
pub(super) struct Private(BTreeMap<[u8; 16], Vec<u8>>);

/// GetPrivateData の答えと、写すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fetch {
    /// データが無い。大きさは 0。
    Missing,
    /// 大きさだけを答える。
    Size,
    /// 置き場が足りない。大きさは答える。
    Short,
    /// 写す。
    Copy,
}

/// `size` バイトの置き場 (`None` は NULL) に、`stored` バイトのデータ (`None` は無い) を求めた答え。
///
/// # 契約
/// - 後: 無ければ `Missing`、置き場が NULL なら `Size`、足りなければ `Short`、足りれば `Copy` @kani(dxgi_private_data_fits) @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<usize>, Option<usize>) -> Fetch)]
pub(super) const fn fetch(stored: Option<usize>, room: Option<usize>) -> Fetch {
    match (stored, room) {
        (None, _) => Fetch::Missing,
        (Some(_), None) => Fetch::Size,
        (Some(stored), Some(room)) => if room < stored { Fetch::Short } else { Fetch::Copy },
    }
}

/// SetPrivateData — `name` のデータを付け替える。
///
/// # 契約
/// - 拒む: 面でない、読めない番地、大きさのある NULL のデータなら `End`
/// - 後: データの番地が NULL で大きさが 0 なら外し、付いていれば S_OK、無ければ S_FALSE。他は写して S_OK @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn set_private_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, size, data): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetPrivateData";
    let id = ctx.dll().id(API, this)?;
    let mut key = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(name), &mut key).or_unsupported(API, DxgiCase::BadPointer)?;
    if data == 0 {
        if size != 0 {
            return Err(unsupported(API, DxgiCase::NullPrivateData));
        }
        let removed = ctx.dll_mut().object_mut(id)?.private.0.remove(&key);
        return Ok(Reply::Return(if removed.is_some() { S_OK } else { S_FALSE }));
    }
    let len = usize::try_from(size).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(data), len).or_unsupported(API, DxgiCase::BadPointer)?;
    ctx.dll_mut().object_mut(id)?.private.0.insert(key, bytes);
    Ok(Reply::Return(S_OK))
}

/// GetPrivateData — `name` のデータを `data` へ写し、大きさを `size` へ書く。
///
/// # 契約
/// - 拒む: 面でないか、読み書きできない番地なら `End`
/// - 後: 無ければ DXGI_ERROR_NOT_FOUND で大きさ 0、`data` が NULL なら S_OK で大きさ、足りなければ DXGI_ERROR_MORE_DATA で大きさ、足りれば写して S_OK で大きさ @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 大きさを書いた後で写せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn get_private_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, size, data): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetPrivateData";
    let id = ctx.dll().id(API, this)?;
    let mut key = [0u8; 16];
    let process = ctx.process();
    abi::read_into(process, ctx.env(), Va::new(name), &mut key).or_unsupported(API, DxgiCase::BadPointer)?;
    let room: u32 = abi::read_value(process, ctx.env(), Va::new(size)).or_unsupported(API, DxgiCase::BadPointer)?;
    let room = usize::try_from(room).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    let stored = ctx.dll().object(id)?.private.0.get(&key).cloned();
    let answer = fetch(stored.as_ref().map(Vec::len), (data != 0).then_some(room));
    let bytes = stored.unwrap_or_default();
    let len = u32::try_from(bytes.len()).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    put(ctx, API, size, &len.to_le_bytes())?;
    if answer == Fetch::Copy {
        put(ctx, API, data, &bytes)?;
    }
    Ok(Reply::Return(match answer {
        Fetch::Missing => NOT_FOUND,
        Fetch::Short => MORE_DATA,
        Fetch::Size | Fetch::Copy => S_OK,
    }))
}

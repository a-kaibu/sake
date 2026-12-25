//! オブジェクトに付けるデータ (SetPrivateData・GetPrivateData)。
//!
//! 実機 (guest/d3d11make.golden・d3d11swap.golden): データはオブジェクトに一つで、どの面から付けても同じ。
//! ゲストのオブジェクトも付けられる (guest/d3d11tags.golden): 付けると新しい物の AddRef、置き換えた古い物の Release の順に呼び、
//! 取り出すたびに AddRef を呼び、持ち主が消えると Release を呼ぶ。

use sake_save::Save;
use sake::win::series::{Method, methods};
use sake::win::args::{ComObject, DataLength};
use std::collections::BTreeMap;

use super::object::{Id, put};
use super::{Dxgi, MORE_DATA, NOT_FOUND, S_FALSE};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::dxgi::cases::DxgiCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;

/// 名前 (GUID) から付けたデータへ。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub(super) struct Private(BTreeMap<[u8; 16], Kept>);

/// 付けた一つのデータ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Kept {
    /// 写したバイト。
    #[save(1)]
    Bytes(#[save(1)] Vec<u8>),
    /// ゲストのオブジェクト (NULL もある)。
    #[save(2)]
    Object(#[save(1)] u32),
}

impl Kept {
    /// GetPrivateData の写すバイト。
    ///
    /// # 契約
    /// - 後: 写したバイトか、オブジェクトの番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どのバイトの並びでも (写すだけ)
    fn bytes(&self) -> Vec<u8> {
        match self {
            Kept::Bytes(bytes) => bytes.clone(),
            Kept::Object(object) => object.to_le_bytes().to_vec(),
        }
    }

    /// 参照を持っているゲストのオブジェクト。
    ///
    /// # 契約
    /// - 拒む: バイトか NULL なら `None`
    /// - 後: オブジェクトの番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    const fn guest(&self) -> Option<u32> {
        match self {
            Kept::Bytes(_) | Kept::Object(0) => None,
            Kept::Object(object) => Some(*object),
        }
    }
}

impl Private {
    /// 参照を持っているゲストのオブジェクトの全て。
    ///
    /// # 契約
    /// - 後: 名前の順の番地 @test(sake::guests d3d11tags::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    pub(super) fn guests(&self) -> Vec<u32> {
        self.0.values().filter_map(Kept::guest).collect()
    }
}

/// 処理の関数の答え `reply` の前に、消えたオブジェクトに付いていたゲストのオブジェクトを手放す。
///
/// # 契約
/// - 拒む: 手放す物があるのに、値を返す答えでなければ内部の不変条件の違反
/// - 後: 手放す物が無ければ `reply`。あれば付いていた順に Release を呼び、答えの値を返す @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手放す物の並びを取り出した後で止まる
pub(crate) fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, reply: Reply) -> Result<Reply, End> {
    let farewells = core::mem::take(&mut ctx.dll_mut().farewells);
    if farewells.is_empty() {
        return Ok(reply);
    }
    let Reply::Return(value) = reply else {
        return Err(state("値を返さない関数がオブジェクトを消した"));
    };
    methods(ctx, farewells.into_iter().map(Method::release).collect(), value)
}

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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn set_private_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, size, data): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "SetPrivateData";
    let (id, key) = named(ctx, API, (this, name))?;
    if data.get() == 0 {
        if size.0 != 0 {
            return Err(unsupported(API, DxgiCase::NullPrivateData));
        }
        let removed = ctx.dll_mut().object_mut(id)?.private.0.remove(&key);
        ctx.dll_mut().farewells.extend(removed.as_ref().and_then(Kept::guest));
        return Ok(Reply::Return(if removed.is_some() { S_OK } else { S_FALSE }));
    }
    let len = usize::try_from(size.0).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), data, len).or_unsupported(API, DxgiCase::BadPointer)?;
    let replaced = ctx.dll_mut().object_mut(id)?.private.0.insert(key, Kept::Bytes(bytes));
    ctx.dll_mut().farewells.extend(replaced.as_ref().and_then(Kept::guest));
    Ok(Reply::Return(S_OK))
}

/// SetPrivateDataInterface — `name` のデータを、ゲストのオブジェクト `object` にする。
///
/// # 契約
/// - 拒む: 面でないか、読めない名前なら `End`
/// - 後: S_OK で、NULL も付く。新しいオブジェクトの AddRef、置き換えた古いオブジェクトの Release の順に呼ぶ @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 付けた後で、表を読めずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn set_private_data_interface(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, object): (ComObject, Va, ComObject)) -> Result<Reply, End> {
    let (id, key) = named(ctx, "SetPrivateDataInterface", (this, name))?;
    let new = Kept::Object(object.0);
    let mut rest: Vec<Method> = new.guest().into_iter().map(Method::add_ref).collect();
    let replaced = ctx.dll_mut().object_mut(id)?.private.0.insert(key, new);
    rest.extend(replaced.as_ref().and_then(Kept::guest).map(Method::release));
    methods(ctx, rest, S_OK)
}

/// 面 `this` のオブジェクトと、`name` の指す名前。
///
/// # 契約
/// - 拒む: 面でないか、読めない名前なら `End`
/// - 後: オブジェクトの番号と名前の 16 バイト @test(sake::guests d3d11make::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。オブジェクトは変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, Va)) -> Result<(Id, [u8; 16]), End>)]
fn named(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, name): (ComObject, Va)) -> Result<(Id, [u8; 16]), End> {
    let id = ctx.dll().id(api, this.0)?;
    let mut key = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), name, &mut key).or_unsupported(api, DxgiCase::BadPointer)?;
    Ok((id, key))
}

/// GetPrivateData — `name` のデータを `data` へ写し、大きさを `size` へ書く。
///
/// # 契約
/// - 拒む: 面でないか、読み書きできない番地なら `End`
/// - 後: 無ければ DXGI_ERROR_NOT_FOUND で大きさ 0、`data` が NULL なら S_OK で大きさ、足りなければ DXGI_ERROR_MORE_DATA で大きさ、足りれば写して S_OK で大きさ。写したゲストのオブジェクトは AddRef を呼ぶ @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 大きさを書いた後で写せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_private_data(ctx: &mut Ctx<'_, '_, Dxgi>, (this, name, size, data): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetPrivateData";
    let (id, key) = named(ctx, API, (this, name))?;
    let room: u32 = abi::read_value(ctx.process(), ctx.env(), size).or_unsupported(API, DxgiCase::BadPointer)?;
    let room = usize::try_from(room).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    let stored = ctx.dll().object(id)?.private.0.get(&key).cloned();
    let bytes = stored.as_ref().map(Kept::bytes);
    let answer = fetch(bytes.as_ref().map(Vec::len), (data.get() != 0).then_some(room));
    let bytes = bytes.unwrap_or_default();
    let len = u32::try_from(bytes.len()).map_err(|_| unsupported(API, DxgiCase::BadPointer))?;
    put(ctx, API, size.get(), &len.to_le_bytes())?;
    if answer == Fetch::Copy {
        put(ctx, API, data.get(), &bytes)?;
        if let Some(object) = stored.as_ref().and_then(Kept::guest) {
            return methods(ctx, vec![Method::add_ref(object)], S_OK);
        }
    }
    Ok(Reply::Return(match answer {
        Fetch::Missing => NOT_FOUND,
        Fetch::Short => MORE_DATA,
        Fetch::Size | Fetch::Copy => S_OK,
    }))
}

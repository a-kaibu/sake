//! 道筋から作る項目 (`SHCreateItemFromParsingName` と、その `IShellItem`)。中身と規則は
//! [`sake_shell32_core::item`] (guest/shellitem.golden)。
//!
//! 測っていない形 (URL などの名前、他の IID、結合の文脈、表示と順序の測っていない形) は `Unsupported`。

mod facts;
mod methods;

use methods::{bind_to_handler, compare, get_attributes, get_display_name, get_parent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake_shell32_core::item::{self as core, Alias, Item, Parsed};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// IID_IShellItem。
const IID_ISHELLITEM: [u8; 16] = guid(0x43826D1E_E718_42EE_BC55_A1E261C37BFE);
/// IID_IDataObject (項目が答えないと測った IID)。
const IID_IDATAOBJECT: [u8; 16] = guid(0x0000010E_0000_0000_C000_000000000046);
/// 名前の長さの上限。
const MAX_NAME: usize = 32_767;

/// 項目を作る関数。
pub static APIS: [Api; 1] = [api!(Shell32, "SHCreateItemFromParsingName", sh_create_item_from_parsing_name, loads Unmeasured)];

/// IShellItem (並びは shobjidl_core.h の宣言の順)。
pub static ISHELLITEM: Interface = Interface {
    module: sake::win::api::Dll::Shell32,
    name: "IShellItem",
    slots: &[
        Slot::Api(api!(Shell32, "IShellItem::QueryInterface", query_interface)),
        Slot::Api(api!(Shell32, "IShellItem::AddRef", add_ref)),
        Slot::Api(api!(Shell32, "IShellItem::Release", release)),
        Slot::Api(api!(Shell32, "IShellItem::BindToHandler", bind_to_handler)),
        Slot::Api(api!(Shell32, "IShellItem::GetParent", get_parent)),
        Slot::Api(api!(Shell32, "IShellItem::GetDisplayName", get_display_name)),
        Slot::Api(api!(Shell32, "IShellItem::GetAttributes", get_attributes)),
        Slot::Api(api!(Shell32, "IShellItem::Compare", compare)),
    ],
};

/// IUnknown として渡すポインタの表。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Shell32,
    name: "IShellItem の IUnknown",
    slots: &[
        Slot::Api(api!(Shell32, "IShellItem::QueryInterface", query_interface)),
        Slot::Api(api!(Shell32, "IShellItem::AddRef", add_ref)),
        Slot::Api(api!(Shell32, "IShellItem::Release", release)),
    ],
};

/// 項目が答えるインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Unknown,
    Item,
}

/// 項目が IID `iid` に答えるインターフェイス (答えなければ `None`)。
///
/// # 契約
/// - 拒む: IUnknown・IShellItem・IDataObject の他は `ItemInterface`
/// - 後: IDataObject は `None` @test(sake::guests shellitem::the_default_host_matches_windows)
#[flux_rs::spec(fn([u8; 16]) -> Result<Option<Face>, Shell32Case>)]
const fn wanted(iid: [u8; 16]) -> Result<Option<Face>, Shell32Case> {
    match iid {
        IID_IUNKNOWN => Ok(Some(Face::Unknown)),
        IID_ISHELLITEM => Ok(Some(Face::Item)),
        IID_IDATAOBJECT => Ok(None),
        _ => Err(Shell32Case::ItemInterface),
    }
}

/// 書けなければ呼び出し元の access violation にして、`bytes` を `out` へ書く。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, &[u8], Reply) -> Result<Reply, End>)]
fn put(ctx: &mut Ctx<'_, '_, Shell32>, out: Va, bytes: &[u8], reply: Reply) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, bytes)?, reply))
}

/// ポインタ `this` の項目のオブジェクト。
#[flux_rs::spec(fn(&Ctx<Shell32>, &str, u32) -> Result<u32, End>)]
fn object(ctx: &Ctx<'_, '_, Shell32>, api: &'static str, this: u32) -> Result<u32, End> {
    ctx.dll().items.object_of(this).ok_or(unsupported(api, Shell32Case::NotShellItem))
}

/// オブジェクト `object` のインターフェイス `face` のポインタ。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Face) -> Result<u32, End>)]
fn pointer(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32, face: Face) -> Result<u32, End> {
    if face == Face::Item {
        return Ok(object);
    }
    if let Some(unknown) = ctx.dll().items.unknown_of(object) {
        return Ok(unknown);
    }
    let unknown = ctx.com_object(&IUNKNOWN)?;
    ctx.dll_mut().items.name_unknown(Alias { object, pointer: unknown }).ok_or(unsupported(api, Shell32Case::NotShellItem))?;
    Ok(unknown)
}

/// 項目 `item` の新しいオブジェクト。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Item) -> Result<u32, End>)]
fn open(ctx: &mut Ctx<'_, '_, Shell32>, item: Item) -> Result<u32, End> {
    let created = ctx.com_object(&ISHELLITEM)?;
    ctx.dll_mut().items.open(created, item);
    Ok(created)
}

/// 作れない名前の答え: 出力先に NULL を書き、`error` があれば最後のエラーにする。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, u32, Option<WinError>) -> Result<Reply, End>)]
fn refuse_name(ctx: &mut Ctx<'_, '_, Shell32>, out: Va, result: u32, error: Option<WinError>) -> Result<Reply, End> {
    let reply = match error {
        Some(error) => ctx.fail(error, result)?,
        None => Reply::Return(result),
    };
    put(ctx, out, &0_u32.to_le_bytes(), reply)
}

/// `SHCreateItemFromParsingName(名前, 結合の文脈, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 結合の文脈、NULL の出力先、測っていない IID と名前は `Unsupported`
/// - 後: COM を初期化していなければ CO_E_NOTINITIALIZED。NULL の名前は E_INVALIDARG。名前の誤りと無い項目は測った HRESULT と
///   最後のエラーで、出力先は NULL。有れば新しい項目を書いて S_OK @test(sake::guests shellitem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 項目を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn sh_create_item_from_parsing_name(ctx: &mut Ctx<'_, '_, Shell32>, (name, context, iid, out): (Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SHCreateItemFromParsingName";
    if context.get() != 0 {
        return Err(unsupported(API, Shell32Case::ItemBindContext));
    }
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullItemOutput));
    }
    if !super::needs::com_initialized(ctx) {
        return refuse_name(ctx, out, core::CO_E_NOTINITIALIZED, Some(WinError::SUCCESS));
    }
    if name.get() == 0 {
        return refuse_name(ctx, out, core::E_INVALIDARG, None);
    }
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    let units = abi::read_wide(ctx.process(), ctx.env(), name, MAX_NAME).ok().flatten().ok_or(unsupported(API, Shell32Case::UnreadableItemName))?;
    let units = units.units().to_vec();
    let found = match core::parse(&units) {
        Parsed::Computer => Item::Computer,
        Parsed::Drive => Item::Drive,
        Parsed::Below(parts) => match facts::locate(ctx, API, &parts)? {
            Ok(item) => item,
            Err((result, error)) => return refuse_name(ctx, out, result, Some(error)),
        },
        Parsed::Relative { nested, parts } => {
            facts::absent_from_desktop(ctx, API, &parts)?;
            let error = if nested { WinError::PATH_NOT_FOUND } else { WinError::FILE_NOT_FOUND };
            return refuse_name(ctx, out, core::E_FILE_NOT_FOUND, Some(error));
        }
        Parsed::NoDrive => return refuse_name(ctx, out, core::E_NO_DRIVE, Some(WinError::code::<0x103>())),
        Parsed::Malformed(malformed) => return refuse_name(ctx, out, malformed.result, malformed.error.map(facts::win_error)),
        Parsed::Unmeasured => return Err(unsupported(API, Shell32Case::UnmeasuredItemName)),
    };
    let Some(face) = wanted(iid).map_err(|case| unsupported(API, case))? else {
        return refuse_name(ctx, out, core::E_NOINTERFACE, Some(WinError::SUCCESS));
    };
    let drive = found == Item::Drive;
    let created = open(ctx, found)?;
    let object = pointer(ctx, API, created, face)?;
    ctx.set_last_error(if drive { WinError::MORE_DATA } else { WinError::SUCCESS })?;
    put(ctx, out, &object.to_le_bytes(), Reply::Return(S_OK))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: 項目でないポインタ、測っていない IID なら `Unsupported`
/// - 後: IUnknown と IShellItem はそのポインタを書き参照を一つ増やして S_OK、IDataObject は NULL で E_NOINTERFACE @test(sake::guests shellitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Shell32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IShellItem::QueryInterface";
    let object = object(ctx, API, this.0)?;
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    let (address, result) = match wanted(iid).map_err(|case| unsupported(API, case))? {
        Some(face) => {
            ctx.dll_mut().items.add_reference(object).ok_or(unsupported(API, Shell32Case::NotShellItem))?;
            (pointer(ctx, API, object, face)?, S_OK)
        }
        None => (0, core::E_NOINTERFACE),
    };
    put(ctx, out, &address.to_le_bytes(), Reply::Return(result))
}

/// IUnknown::AddRef。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IShellItem::AddRef";
    let object = object(ctx, API, this.0)?;
    let left = ctx.dll_mut().items.add_reference(object).ok_or(unsupported(API, Shell32Case::NotShellItem))?;
    Ok(Reply::Return(left))
}

/// IUnknown::Release。残りが 0 なら区画を空ける。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IShellItem::Release";
    let object = object(ctx, API, this.0)?;
    let (left, freed) = ctx.dll_mut().items.release(object).ok_or(unsupported(API, Shell32Case::NotShellItem))?;
    for pointer in freed {
        ctx.free_com_object(pointer)?;
    }
    Ok(Reply::Return(left))
}

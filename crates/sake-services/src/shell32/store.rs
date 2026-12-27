//! ウィンドウのプロパティの保管所 (`SHGetPropertyStoreForWindow` と、その `IPropertyStore`)。中身と規則は
//! [`sake_shell32_core::store`] (guest/winprops.golden)。
//!
//! 測っていない形 (他の IID・鍵・値の型、デスクトップのウィンドウ、NULL の出力先) は `Unsupported`。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, Hwnd, Number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use sake_shell32_core::store::{Answered, E_INVALIDARG, Key, Kind, Value};

use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// IID_IPropertyStore。
const IID_IPROPERTYSTORE: [u8; 16] = guid(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);
/// IID_IPersist (保管所が答えないと測った IID)。
const IID_IPERSIST: [u8; 16] = guid(0x0000010C_0000_0000_C000_000000000046);
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// PROPVARIANT の型。
const VT_EMPTY: u16 = 0;
const VT_BOOL: u16 = 11;
const VT_LPWSTR: u16 = 31;
/// 文字列の値の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_TEXT: usize = 32_767;

/// 保管所を作る関数。
pub static APIS: [Api; 1] = [api!(Shell32, "SHGetPropertyStoreForWindow", sh_get_property_store_for_window, loads Unmeasured)];

/// IPropertyStore (並びは propsys.h の宣言の順)。
pub static IPROPERTYSTORE: Interface = Interface {
    module: sake::win::api::Dll::Shell32,
    name: "IPropertyStore",
    slots: &[
        Slot::Api(api!(Shell32, "IPropertyStore::QueryInterface", query_interface)),
        Slot::Api(api!(Shell32, "IPropertyStore::AddRef", add_ref)),
        Slot::Api(api!(Shell32, "IPropertyStore::Release", release)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetCount", get_count)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetAt", get_at)),
        Slot::Api(api!(Shell32, "IPropertyStore::GetValue", get_value)),
        Slot::Api(api!(Shell32, "IPropertyStore::SetValue", set_value)),
        Slot::Api(api!(Shell32, "IPropertyStore::Commit", commit)),
    ],
};

/// IUnknown として渡すポインタの表 (IPropertyStore の表の初めの三つと同じ)。
pub static IUNKNOWN: Interface = Interface {
    module: sake::win::api::Dll::Shell32,
    name: "IPropertyStore の IUnknown",
    slots: &[
        Slot::Api(api!(Shell32, "IPropertyStore::QueryInterface", query_interface)),
        Slot::Api(api!(Shell32, "IPropertyStore::AddRef", add_ref)),
        Slot::Api(api!(Shell32, "IPropertyStore::Release", release)),
    ],
};

/// 保管所が答えるインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Unknown,
    Store,
}

/// 保管所が IID `iid` に答えるインターフェイス (答えなければ `None`)。
///
/// # 契約
/// - 拒む: IUnknown・IPropertyStore・IPersist の他は `UnmeasuredStoreInterface`
/// - 後: IPersist は `None` @test(sake::guests winprops::the_default_host_matches_windows)
#[flux_rs::spec(fn([u8; 16]) -> Result<Option<Face>, Shell32Case>)]
const fn wanted(iid: [u8; 16]) -> Result<Option<Face>, Shell32Case> {
    match iid {
        IID_IUNKNOWN => Ok(Some(Face::Unknown)),
        IID_IPROPERTYSTORE => Ok(Some(Face::Store)),
        IID_IPERSIST => Ok(None),
        _ => Err(Shell32Case::UnmeasuredStoreInterface),
    }
}

/// ポインタ `this` の保管所。作っていないポインタは `Unsupported`。
#[flux_rs::spec(fn(&Ctx<Shell32>, &str, u32) -> Result<u32, End>)]
fn object(ctx: &Ctx<'_, '_, Shell32>, api: &'static str, this: u32) -> Result<u32, End> {
    ctx.dll().stores.object_of(this).ok_or(unsupported(api, Shell32Case::NotPropertyStore))
}

/// 保管所 `object` のインターフェイス `face` のポインタ。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Face) -> Result<u32, End>)]
fn pointer(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32, face: Face) -> Result<u32, End> {
    if face == Face::Store {
        return Ok(object);
    }
    if let Some(unknown) = ctx.dll().stores.unknown_of(object) {
        return Ok(unknown);
    }
    let unknown = ctx.com_object(&IUNKNOWN)?;
    ctx.dll_mut().stores.name_unknown(object, unknown).ok_or(unsupported(api, Shell32Case::NotPropertyStore))?;
    Ok(unknown)
}

/// 書けなければ呼び出し元の access violation にして、`bytes` を `out` へ書く。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Va, &[u8], Reply) -> Result<Reply, End>)]
fn put(ctx: &mut Ctx<'_, '_, Shell32>, out: Va, bytes: &[u8], reply: Reply) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, bytes)?, reply))
}

/// HRESULT と最後のエラーの答え。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Answered) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Shell32>, answered: Answered) -> Result<Reply, End> {
    match answered.error {
        Some(error) => ctx.fail(error, answered.result),
        None => Ok(Reply::Return(answered.result)),
    }
}

/// `SHGetPropertyStoreForWindow(ウィンドウ, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない IID、NULL の出力先、デスクトップのウィンドウは `Unsupported`
/// - 後: NULL のウィンドウは E_INVALIDARG で出力先に触れない。答えない IID は NULL を書いて E_NOINTERFACE。他は新しい保管所の
///   ポインタを書いて S_OK (無いウィンドウは最後のエラー 1400) @test(sake::guests winprops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 保管所を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (Hwnd, Va, Va)) -> Result<Reply, End>)]
fn sh_get_property_store_for_window(ctx: &mut Ctx<'_, '_, Shell32>, (window, iid, out): (Hwnd, Va, Va)) -> Result<Reply, End> {
    const API: &str = "SHGetPropertyStoreForWindow";
    if out.get() == 0 {
        return Err(unsupported(API, Shell32Case::NullStoreOutput));
    }
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    if window.0 == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let Some(face) = wanted(iid).map_err(|case| unsupported(API, case))? else {
        return put(ctx, out, &0_u32.to_le_bytes(), Reply::Return(E_NOINTERFACE));
    };
    if super::needs::is_desktop(window.0) {
        return Err(unsupported(API, Shell32Case::DesktopStore));
    }
    let alive = super::needs::window_exists(ctx, window.0);
    let created = ctx.com_object(&IPROPERTYSTORE)?;
    ctx.dll_mut().stores.open(created, window.0);
    let object = pointer(ctx, API, created, face)?;
    let reply = if alive { Reply::Return(S_OK) } else { ctx.fail(WinError::INVALID_WINDOW_HANDLE, S_OK)? };
    put(ctx, out, &object.to_le_bytes(), reply)
}

/// 保管所 `object` のウィンドウが在るか。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<bool, End>)]
fn alive(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, object: u32) -> Result<bool, End> {
    let window = ctx.dll().stores.window_of(object).ok_or(unsupported(api, Shell32Case::NotPropertyStore))?;
    Ok(super::needs::window_exists(ctx, window))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: 保管所でないポインタ、測っていない IID なら `Unsupported`
/// - 後: IUnknown と IPropertyStore はそのポインタを書き参照を一つ増やして S_OK、IPersist は NULL で E_NOINTERFACE @test(sake::guests winprops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Shell32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::QueryInterface";
    let object = object(ctx, API, this.0)?;
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    let (address, result) = match wanted(iid).map_err(|case| unsupported(API, case))? {
        Some(face) => {
            ctx.dll_mut().stores.add_reference(object).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
            (pointer(ctx, API, object, face)?, S_OK)
        }
        None => (0, E_NOINTERFACE),
    };
    put(ctx, out, &address.to_le_bytes(), Reply::Return(result))
}

/// IUnknown::AddRef。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::AddRef";
    let object = object(ctx, API, this.0)?;
    let left = ctx.dll_mut().stores.add_reference(object).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    Ok(Reply::Return(left))
}

/// IUnknown::Release。残りが 0 なら区画を空ける。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::Release";
    let object = object(ctx, API, this.0)?;
    let (left, freed) = ctx.dll_mut().stores.release(object).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    for pointer in freed {
        ctx.free_com_object(pointer)?;
    }
    Ok(Reply::Return(left))
}

/// IPropertyStore::GetCount。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_count(ctx: &mut Ctx<'_, '_, Shell32>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetCount";
    let alive = alive(ctx, API, this.0)?;
    let (answered, count) = ctx.dll_mut().stores.count(this.0, alive).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    let reply = answer(ctx, answered)?;
    put(ctx, out, &count.to_le_bytes(), reply)
}

/// IPropertyStore::GetAt。鍵が無ければ出力先に触れない。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Number, Va)) -> Result<Reply, End>)]
fn get_at(ctx: &mut Ctx<'_, '_, Shell32>, (this, index, out): (ComObject, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetAt";
    let alive = alive(ctx, API, this.0)?;
    let (answered, key) = ctx.dll_mut().stores.at(this.0, alive, index.0).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    let reply = answer(ctx, answered)?;
    let Some(key) = key else {
        return Ok(reply);
    };
    let mut bytes = [0u8; 20];
    let (format, id) = bytes.split_at_mut(16);
    format.copy_from_slice(&sake_shell32_core::store::APP_USER_MODEL);
    id.copy_from_slice(&key.id().to_le_bytes());
    put(ctx, out, &bytes, reply)
}

/// PROPERTYKEY を読む。測っていない鍵は `Unsupported`。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, Va) -> Result<Result<Key, Reply>, End>)]
fn key_at(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, at: Va) -> Result<Result<Key, Reply>, End> {
    let bytes = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut format = [0u8; 16];
    let (head, tail) = bytes.split_at(16);
    format.copy_from_slice(head);
    let id = tail.first_chunk::<4>().map(|&id| u32::from_le_bytes(id));
    id.and_then(|id| Key::of(format, id)).map(Ok).ok_or(unsupported(api, Shell32Case::UnmeasuredPropertyKey))
}

/// PROPVARIANT のバイト列。型 `kind` と 8 バイト目の語 `word`。
fn variant(kind: u16, word: u32) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    let (head, rest) = bytes.split_at_mut(2);
    head.copy_from_slice(&kind.to_le_bytes());
    let (_, value) = rest.split_at_mut(6);
    let (low, _) = value.split_at_mut(4);
    low.copy_from_slice(&word.to_le_bytes());
    bytes
}

/// IPropertyStore::GetValue。文字列はタスクのメモリに写して渡す。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn get_value(ctx: &mut Ctx<'_, '_, Shell32>, (this, key, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetValue";
    let alive = alive(ctx, API, this.0)?;
    let key = match key_at(ctx, API, key)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let (answered, value) = ctx.dll().stores.get(this.0, alive, key).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    let bytes = match value {
        None => variant(VT_EMPTY, 0),
        Some(Value::Flag(flag)) => variant(VT_BOOL, u32::from(flag)),
        Some(Value::Text(text)) => {
            let bytes: Vec<u8> = text.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
            let length = u32::try_from(bytes.len()).map_err(|_| unsupported(API, Shell32Case::HeapExhausted))?;
            let block = ctx.heap_alloc(length)?.ok_or(unsupported(API, Shell32Case::HeapExhausted))?;
            ctx.write_or_raise(Va::new(block), &bytes)?.map_err(|_| unsupported(API, Shell32Case::HeapExhausted))?;
            variant(VT_LPWSTR, block)
        }
    };
    let reply = answer(ctx, answered)?;
    put(ctx, out, &bytes, reply)
}

/// IPropertyStore::SetValue。
///
/// # 契約
/// - 拒む: 保管所でないポインタ、測っていない鍵と、鍵の型でも `VT_EMPTY` でもない値は `Unsupported`
/// - 後: [`sake_shell32_core::store::Stores::set`] の答え @test(sake::guests winprops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn set_value(ctx: &mut Ctx<'_, '_, Shell32>, (this, key, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::SetValue";
    let alive = alive(ctx, API, this.0)?;
    let key = match key_at(ctx, API, key)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let [k0, k1, _, _, _, _, _, _, a0, a1, a2, a3, _, _, _, _] = match ctx.read_or_raise::<[u8; 16]>(value)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let kind = u16::from_le_bytes([k0, k1]);
    let word = u32::from_le_bytes([a0, a1, a2, a3]);
    let unmeasured = unsupported(API, Shell32Case::UnmeasuredPropertyValue);
    let value = match (kind, key.kind()) {
        (VT_EMPTY, _) => None,
        (VT_BOOL, Kind::Flag) => match u16::from_le_bytes([a0, a1]) {
            flag @ (0 | 0xFFFF) => Some(Value::Flag(flag)),
            _ => return Err(unmeasured),
        },
        (VT_LPWSTR, Kind::Text) => {
            if word == 0 {
                return Err(unmeasured);
            }
            let text = sake::win::abi::read_wide(ctx.process(), ctx.env(), Va::new(word), MAX_TEXT).map_err(|_| unsupported(API, Shell32Case::UnmeasuredPropertyValue))?;
            Some(Value::Text(text.ok_or(unmeasured)?.units().to_vec()))
        }
        _ => return Err(unmeasured),
    };
    let answered = ctx.dll_mut().stores.set(this.0, alive, key, value).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    answer(ctx, answered)
}

/// IPropertyStore::Commit。中身はすぐに書くので S_OK。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
fn commit(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    alive(ctx, "IPropertyStore::Commit", this.0)?;
    Ok(Reply::Return(S_OK))
}

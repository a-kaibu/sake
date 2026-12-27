//! IPropertyStore の中身を読み書きする方法。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake_shell32_core::store::{Answered, Key, Kind, Target, Value};

use super::put;
use crate::shell32::Shell32;
use crate::shell32::cases::Shell32Case;

/// PROPVARIANT の型。
const VT_EMPTY: u16 = 0;
const VT_BOOL: u16 = 11;
const VT_LPWSTR: u16 = 31;
/// 文字列の値の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_TEXT: usize = 32_767;

/// HRESULT と最後のエラーの答え。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Answered) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Shell32>, answered: Answered) -> Result<Reply, End> {
    match answered.error {
        Some(error) => ctx.fail(error, answered.result),
        None => Ok(Reply::Return(answered.result)),
    }
}

/// ポインタ `this` の保管所と、そのウィンドウが在るか。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<Target, End>)]
fn target(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, this: u32) -> Result<Target, End> {
    let object = super::object(ctx, api, this)?;
    let window = ctx.dll().stores.window_of(object).ok_or(unsupported(api, Shell32Case::NotPropertyStore))?;
    Ok(Target { object, alive: crate::shell32::needs::window_exists(ctx, window) })
}

/// IPropertyStore::GetCount。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_count(ctx: &mut Ctx<'_, '_, Shell32>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetCount";
    let target = target(ctx, API, this.0)?;
    let (answered, count) = ctx.dll_mut().stores.count(target).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    let reply = answer(ctx, answered)?;
    put(ctx, out, &count.to_le_bytes(), reply)
}

/// IPropertyStore::GetAt。鍵が無ければ出力先に触れない。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Number, Va)) -> Result<Reply, End>)]
pub(super) fn get_at(ctx: &mut Ctx<'_, '_, Shell32>, (this, index, out): (ComObject, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetAt";
    let target = target(ctx, API, this.0)?;
    let (answered, key) = ctx.dll_mut().stores.at(target, index.0).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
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

/// 鍵を取る呼び出しの、保管所と鍵。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, Va) -> Result<Result<(Target, Key), Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, this: u32, key: Va) -> Result<Result<(Target, Key), Reply>, End> {
    let target = target(ctx, api, this)?;
    Ok(key_at(ctx, api, key)?.map(|key| (target, key)))
}

/// PROPVARIANT のバイト列。型 `kind` と 8 バイト目の語 `word`。
const fn variant(kind: u16, word: u32) -> [u8; 16] {
    let [k0, k1] = kind.to_le_bytes();
    let [a0, a1, a2, a3] = word.to_le_bytes();
    [k0, k1, 0, 0, 0, 0, 0, 0, a0, a1, a2, a3, 0, 0, 0, 0]
}

/// IPropertyStore::GetValue。文字列はタスクのメモリに写して渡す。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_value(ctx: &mut Ctx<'_, '_, Shell32>, (this, key, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::GetValue";
    let (target, key) = match asked(ctx, API, this.0, key)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let (answered, value) = ctx.dll().stores.get(target, key).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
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
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, Shell32>, (this, key, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IPropertyStore::SetValue";
    let (target, key) = match asked(ctx, API, this.0, key)? {
        Ok(asked) => asked,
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
    let answered = ctx.dll_mut().stores.set(target, key, value).ok_or(unsupported(API, Shell32Case::NotPropertyStore))?;
    answer(ctx, answered)
}

/// IPropertyStore::Commit。中身はすぐに書くので S_OK。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn commit(ctx: &mut Ctx<'_, '_, Shell32>, (this,): (ComObject,)) -> Result<Reply, End> {
    target(ctx, "IPropertyStore::Commit", this.0)?;
    Ok(Reply::Return(S_OK))
}

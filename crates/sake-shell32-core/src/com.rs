//! shell32 の COM のオブジェクトに共通の処理。オブジェクトの種類は [`Class`] が表す。

#[cfg(test)]
mod tests;

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use crate::cases::Shell32Case;
use crate::item::{E_NOINTERFACE, S_OK};
use crate::objects::{Alias, Objects};
use crate::shell::{Known, Shell, guest, refused};

/// IID_IUnknown。
pub(crate) const IID_IUNKNOWN: [u8; 16] = sake_num::guid(0x0000_0000_0000_0000_C000_0000_0000_0046);

/// COM の区画が指す関数の表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interface {
    /// IShellItem。
    Item,
    /// 項目の IUnknown。
    ItemUnknown,
    /// IPropertyStore。
    Store,
    /// 保管所の IUnknown。
    StoreUnknown,
}

/// 答えるインターフェイス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// IUnknown (本来のインターフェイスと別のポインタ)。
    Unknown,
    /// 本来のインターフェイス。
    Main,
}

/// オブジェクトの一つの種類。
pub trait Class {
    /// 中身。
    type Value;
    /// 本来のインターフェイスの表。
    const MAIN: Interface;
    /// IUnknown として渡すポインタの表。
    const UNKNOWN: Interface;
    /// 作っていないポインタを断る訳。
    const MISSING: Shell32Case;

    /// 作ったものの表。
    fn table(known: &mut Known) -> &mut Objects<Self::Value>;

    /// IID `iid` に答えるインターフェイス (答えなければ `None`)。
    ///
    /// # Errors
    /// 測っていない IID。
    fn wanted(iid: [u8; 16]) -> Result<Option<Face>, Shell32Case>;
}

/// 語 `value` を `out` に書いて `answer` を返す。
pub(crate) fn put(state: &mut dyn Shell, out: Va, value: u32, answer: Answer) -> Result<Answer, Halt> {
    guest(state).write_words(out, &[value])?;
    Ok(answer)
}

/// ポインタ `value` を `out` に番地の幅で書いて `answer` を返す。
pub(crate) fn put_pointer(state: &mut dyn Shell, out: WordOut, value: u32, answer: Answer) -> Result<Answer, Halt> {
    guest(state).write(out.at(), &out.encoded(value))?;
    Ok(answer)
}

/// 中身が `value` の、参照が 1 の新しいオブジェクトの、インターフェイス `face` のポインタ。
pub(crate) fn created<C: Class>(state: &mut dyn Shell, value: C::Value, face: Face) -> Result<u32, Halt> {
    let object = open::<C>(state, value)?;
    pointer::<C>(state, object, face)
}

/// 中身が `value` の、参照が 1 の新しいオブジェクト。
pub(crate) fn open<C: Class>(state: &mut dyn Shell, value: C::Value) -> Result<u32, Halt> {
    let created = state.create(C::MAIN)?;
    C::table(state.known()).open(created, value);
    Ok(created)
}

/// ポインタ `this` のオブジェクト。
pub(crate) fn object<C: Class>(state: &mut dyn Shell, this: ComObject) -> Result<u32, Halt> {
    C::table(state.known()).object_of(this.0).ok_or_else(|| refused(C::MISSING))
}

/// オブジェクト `object` のインターフェイス `face` のポインタ。
///
/// # 契約
/// - 後: IUnknown のポインタは、初めて問われたときに一度だけ作る @test(references_balance)
fn pointer<C: Class>(state: &mut dyn Shell, object: u32, face: Face) -> Result<u32, Halt> {
    if face == Face::Main {
        return Ok(object);
    }
    if let Some(unknown) = C::table(state.known()).unknown_of(object) {
        return Ok(unknown);
    }
    let unknown = state.create(C::UNKNOWN)?;
    C::table(state.known()).name_unknown(Alias { object, pointer: unknown }).ok_or_else(|| refused(C::MISSING))?;
    Ok(unknown)
}

/// `IUnknown::QueryInterface(this, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 種類 `C` のオブジェクトでないポインタ、測っていない IID
/// - 後: 答えるインターフェイスはそのポインタを書き参照を一つ増やして S_OK、答えないものは NULL を書いて E_NOINTERFACE @test(references_balance) @test(sake::guests shellitem::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn query_interface<C: Class>(state: &mut dyn Shell, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    let object = object::<C>(state, this)?;
    let iid = guest(state).read(iid)?;
    let (address, result) = match C::wanted(iid).map_err(refused)? {
        Some(face) => {
            C::table(state.known()).add_reference(object).ok_or_else(|| refused(C::MISSING))?;
            (pointer::<C>(state, object, face)?, S_OK)
        }
        None => (0, E_NOINTERFACE),
    };
    put_pointer(state, out, address, Answer::new(result))
}

/// `IUnknown::AddRef(this)`。増やした後の数を返す。
///
/// # Errors
/// 種類 `C` のオブジェクトでないポインタ。
pub fn add_ref<C: Class>(state: &mut dyn Shell, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let object = object::<C>(state, this)?;
    C::table(state.known()).add_reference(object).map(Answer::new).ok_or_else(|| refused(C::MISSING))
}

/// `IUnknown::Release(this)`。残りの数を返し、0 なら区画を空ける。
///
/// # Errors
/// 種類 `C` のオブジェクトでないポインタと、空けられない区画。
pub fn release<C: Class>(state: &mut dyn Shell, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let object = object::<C>(state, this)?;
    let (left, freed) = C::table(state.known()).release(object).ok_or_else(|| refused(C::MISSING))?;
    for pointer in freed {
        state.discard(pointer)?;
    }
    Ok(Answer::new(left))
}

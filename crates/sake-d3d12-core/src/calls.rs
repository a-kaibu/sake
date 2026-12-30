//! d3d12.dll の処理の関数。
//!
//! 答えは GPU の無い Windows の WARP のもの (guest/d3d12dev.golden)。区画とブロックを作る・消すのは殻で、[`NewObject`] と [`Discard`] で頼む。

use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt};

use crate::object::{Body, FACES, Kind, Object, Remains, Runtime};

pub mod create;
pub mod device;
pub mod lookup;
pub mod reader;
pub mod signature;
#[cfg(test)]
mod tests;
pub mod unknown;

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// S_FALSE。
pub(crate) const S_FALSE: u32 = 1;
/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// E_POINTER。
pub(crate) const E_POINTER: u32 = 0x8000_4003;
/// E_FAIL。
pub(crate) const E_FAIL: u32 = 0x8000_4005;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;
/// DXGI_ERROR_UNSUPPORTED。
pub(crate) const DXGI_ERROR_UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_DEVICE_RESET。
pub(crate) const DXGI_ERROR_DEVICE_RESET: u32 = 0x887A_0007;

/// 処理の関数の借りる状態。
pub struct State<'a> {
    /// d3d12.dll の状態。
    pub runtime: &'a mut Runtime,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// `kind` のポインタの区画と、`block` バイトのヒープのブロック (0 なら取らない) を作る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewObject {
    /// 種類。
    pub kind: Kind,
    /// ブロックの大きさ。
    pub block: u32,
}

/// 作ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// ポインタの番地 ([`Kind::faces`] の順、無い所は 0)。
    pub faces: [u32; FACES],
    /// ブロックの番地 (取らなければ 0)。
    pub block: u32,
}

impl Ask for NewObject {
    type Reply = Made;
}

/// 消えたオブジェクトの区画とブロックを返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Discard(pub Remains);

impl Ask for Discard {
    type Reply = ();
}

/// 渡すポインタの、頼まれた IID と出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wanted {
    /// IID。
    iid: [u8; 16],
    /// 出力先。
    out: Va,
}

/// 番地 `out` へ番地 `value` を書く。
fn put(guest: &mut Guest<'_>, out: Va, value: u32) -> Result<(), Halt> {
    guest.write(out, &value.to_le_bytes())
}

/// 種類 `kind` が IID を答えないときの答え。
fn refused(guest: &mut Guest<'_>, kind: Kind, out: Va) -> Result<u32, Halt> {
    if kind.clears_refused() {
        put(guest, out, 0)?;
    }
    Ok(E_NOINTERFACE)
}

/// 生きている `object` のポインタを、参照を増やして渡した答え。
fn hand(object: &mut Object, guest: &mut Guest<'_>, Wanted { iid, out }: Wanted) -> Result<u32, Halt> {
    let Some(pointer) = object.answering(&iid) else { return refused(guest, object.body().kind(), out) };
    object.retain()?;
    put(guest, out, pointer)?;
    Ok(S_OK)
}

/// 種類 `kind` の新しいオブジェクトを作る前に、頼まれたポインタを渡せるかを確かめる。IID を答えなければ、作らずに断る答え。
///
/// 出力先に書けなければここで止まるので、作った後に渡せずに残るオブジェクトは無い。
fn unmakeable(guest: &mut Guest<'_>, kind: Kind, Wanted { iid, out }: Wanted) -> Result<Option<u32>, Halt> {
    if kind.answering(&iid).is_none() {
        return refused(guest, kind, out).map(Some);
    }
    guest.writable(out, 4)?;
    Ok(None)
}

/// 作った区画 `faces` を中身 `body` のオブジェクトにして、頼まれたポインタを渡す。
fn publish(state: &mut State<'_>, faces: [u32; FACES], body: Body, Wanted { iid, out }: Wanted) -> Result<Answer, Halt> {
    let pointer = state.runtime.adopt(faces, body)?.answering(&iid);
    put(&mut state.guest, out, pointer.ok_or(Halt::Broken(sake_core::end::Broken::State("答えない IID のために Direct3D 12 のオブジェクトを作った")))?)?;
    Ok(Answer::new(S_OK))
}

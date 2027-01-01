//! `SHGetPropertyStoreForWindow` と、その `IPropertyStore` の処理 (guest/winprops.golden)。
//!
//! 測っていない形 (他の IID・鍵・値の型、デスクトップのウィンドウ、NULL の出力先) は断る。

#[cfg(test)]
mod tests;

use sake_num::guid;
use sake_winapi::args::{ComObject, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;
use sake_winfiles::path::terminated;

use super::{APP_USER_MODEL, E_INVALIDARG, Key, Kind, S_OK, Store, Target, Value};
use crate::cases::Shell32Case;
use crate::com::{Class, Face, IID_IUNKNOWN, Interface, created, object, put, put_pointer};
use crate::item::E_NOINTERFACE;
use crate::objects::Objects;
use crate::shell::{Known, Shell, Window, guest, heap_copy, refused};

/// IID_IPropertyStore。
const IID_IPROPERTYSTORE: [u8; 16] = guid(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);
/// IID_IPersist (保管所が答えないと測った IID)。
const IID_IPERSIST: [u8; 16] = guid(0x0000010C_0000_0000_C000_000000000046);
/// PROPVARIANT の型。
const VT_EMPTY: u16 = 0;
const VT_BOOL: u16 = 11;
const VT_LPWSTR: u16 = 31;
/// 文字列の値の長さの上限 (コマンド行の 32767 文字に合わせる)。
const MAX_TEXT: usize = 32_767;

/// 保管所のオブジェクトの種類。
pub struct Stored;

impl Class for Stored {
    type Value = Store;
    const MAIN: Interface = Interface::Store;
    const UNKNOWN: Interface = Interface::StoreUnknown;
    const MISSING: Shell32Case = Shell32Case::NotPropertyStore;

    fn table(known: &mut Known) -> &mut Objects<Store> {
        &mut known.stores.objects
    }

    fn wanted(iid: [u8; 16]) -> Result<Option<Face>, Shell32Case> {
        match iid {
            IID_IUNKNOWN => Ok(Some(Face::Unknown)),
            IID_IPROPERTYSTORE => Ok(Some(Face::Main)),
            IID_IPERSIST => Ok(None),
            _ => Err(Shell32Case::UnmeasuredStoreInterface),
        }
    }
}

/// 作っていない保管所のポインタを断る訳。
fn missing() -> Halt {
    refused(Shell32Case::NotPropertyStore)
}

/// `SHGetPropertyStoreForWindow(ウィンドウ, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない IID、NULL の出力先、デスクトップのウィンドウ
/// - 後: NULL のウィンドウは E_INVALIDARG で出力先に触れない。答えない IID は NULL を書いて E_NOINTERFACE。他は新しい保管所の
///   ポインタを書いて S_OK (無いウィンドウは最後のエラー 1400) @test(a_store_is_made_for_any_window) @test(sake::guests winprops::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn sh_get_property_store_for_window(state: &mut dyn Shell, (window, iid, out): (Hwnd, Va, WordOut)) -> Result<Answer, Halt> {
    if out.at().get() == 0 {
        return Err(refused(Shell32Case::NullStoreOutput));
    }
    let iid = guest(state).read(iid)?;
    if window.0 == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let Some(face) = Stored::wanted(iid).map_err(refused)? else {
        return put_pointer(state, out, 0, Answer::new(E_NOINTERFACE));
    };
    let answer = match state.window(window) {
        Window::Desktop => return Err(refused(Shell32Case::DesktopStore)),
        Window::Alive => Answer::new(S_OK),
        Window::Absent => Answer::fail(WinError::INVALID_WINDOW_HANDLE, S_OK),
    };
    let address = created::<Stored>(state, Store::of(window.0), face)?;
    put_pointer(state, out, address, answer)
}

/// ポインタ `this` の保管所と、そのウィンドウが在るか。
fn target(state: &mut dyn Shell, this: ComObject) -> Result<Target, Halt> {
    let object = object::<Stored>(state, this)?;
    let window = state.known().stores.window_of(object).ok_or_else(missing)?;
    Ok(Target { object, alive: state.window(Hwnd(window)) == Window::Alive })
}

/// `IPropertyStore::GetCount(this, 出力先)`。
///
/// # 契約
/// - 拒む: 保管所でないポインタ
/// - 後: [`super::Stores::count`] の答えと数 @test(what_is_written_reads_back) @test(sake::guests winprops::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_count(state: &mut dyn Shell, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let target = target(state, this)?;
    let (answer, count) = state.known().stores.count(target).ok_or_else(missing)?;
    put(state, out, count, answer)
}

/// `IPropertyStore::GetAt(this, 番号, 出力先)`。
///
/// # 契約
/// - 拒む: 保管所でないポインタ
/// - 後: [`super::Stores::at`] の答えと鍵。鍵が無ければ出力先に触れない @test(what_is_written_reads_back) @test(sake::guests winprops::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_at(state: &mut dyn Shell, (this, index, out): (ComObject, Number, Va)) -> Result<Answer, Halt> {
    let target = target(state, this)?;
    let (answer, key) = state.known().stores.at(target, index.0).ok_or_else(missing)?;
    if let Some(key) = key {
        let [f0, f1, f2, f3] = APP_USER_MODEL;
        guest(state).write_words(out, &[f0, f1, f2, f3, key.id()])?;
    }
    Ok(answer)
}

/// PROPERTYKEY を読む。測っていない鍵は断る。
fn key_at(state: &mut dyn Shell, at: Va) -> Result<Key, Halt> {
    let [f0, f1, f2, f3, id] = guest(state).words::<5>(at)?;
    Key::of([f0, f1, f2, f3], id).ok_or_else(|| refused(Shell32Case::UnmeasuredPropertyKey))
}

/// PROPVARIANT のバイト列 (32 ビットは 16 バイト、x64 は 24 バイト)。型 `kind` と 8 バイト目の語 `word` (番地も 4 GB 未満)。
fn variant(kind: u16, word: u32, width: Word) -> Vec<u8> {
    let [k0, k1] = kind.to_le_bytes();
    let [a0, a1, a2, a3] = word.to_le_bytes();
    let mut bytes = vec![k0, k1, 0, 0, 0, 0, 0, 0, a0, a1, a2, a3, 0, 0, 0, 0];
    if width == Word::Wide {
        bytes.resize(24, 0);
    }
    bytes
}

/// `IPropertyStore::GetValue(this, 鍵, 出力先)`。
///
/// # 契約
/// - 拒む: 保管所でないポインタ、測っていない鍵、取れないヒープ
/// - 後: [`super::Stores::get`] の答えと値。文字列は CoTaskMemFree で返せるブロックに写して渡す @test(what_is_written_reads_back) @test(sake::guests winprops::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn get_value(state: &mut dyn Shell, (this, key, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let target = target(state, this)?;
    let key = key_at(state, key)?;
    let (answer, value) = state.known().stores.get(target, key).ok_or_else(missing)?;
    let width = state.word();
    let bytes = match value {
        None => variant(VT_EMPTY, 0, width),
        Some(Value::Flag(flag)) => variant(VT_BOOL, u32::from(flag), width),
        Some(Value::Text(text)) => variant(VT_LPWSTR, heap_copy(state, &terminated(&text))?, width),
    };
    guest(state).write(out, &bytes)?;
    Ok(answer)
}

/// 鍵 `key` へ書く PROPVARIANT を読む (`VT_EMPTY` は `None`)。
fn value_at(state: &mut dyn Shell, key: Key, at: Va) -> Result<Option<Value>, Halt> {
    let [k0, k1, _, _, _, _, _, _, a0, a1, a2, a3, _, _, _, _] = guest(state).read::<16>(at)?;
    let unmeasured = || refused(Shell32Case::UnmeasuredPropertyValue);
    match (u16::from_le_bytes([k0, k1]), key.kind()) {
        (VT_EMPTY, _) => Ok(None),
        (VT_BOOL, Kind::Flag) => match u16::from_le_bytes([a0, a1]) {
            flag @ (0 | 0xFFFF) => Ok(Some(Value::Flag(flag))),
            _ => Err(unmeasured()),
        },
        (VT_LPWSTR, Kind::Text) => {
            // x64 の番地は 8 バイト。4 GB 以上の番地は、この実行のプログラムには無い。
            let high = match state.word() {
                Word::Narrow => 0,
                Word::Wide => u32::from_le_bytes(guest(state).read::<4>(Va::new(at.get().wrapping_add(12)))?),
            };
            let text = Va::new(u32::from_le_bytes([a0, a1, a2, a3]));
            if text.get() == 0 || high != 0 {
                return Err(unmeasured());
            }
            let units = refuse_fault(guest(state).wide_string(text, MAX_TEXT), Shell32Case::UnmeasuredPropertyValue)?;
            units.map(|units| Some(Value::Text(units))).ok_or_else(unmeasured)
        }
        _ => Err(unmeasured()),
    }
}

/// `IPropertyStore::SetValue(this, 鍵, 値)`。
///
/// # 契約
/// - 拒む: 保管所でないポインタ、測っていない鍵と、鍵の型でも `VT_EMPTY` でもない値
/// - 後: [`super::Stores::set`] の答え @test(what_is_written_reads_back) @test(sake::guests winprops::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn set_value(state: &mut dyn Shell, (this, key, value): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let target = target(state, this)?;
    let key = key_at(state, key)?;
    let value = value_at(state, key, value)?;
    state.known().stores.set(target, key, value).ok_or_else(missing)
}

/// `IPropertyStore::Commit(this)`。中身は書いたときに変わるので S_OK。
///
/// # Errors
/// 保管所でないポインタ。
pub fn commit(state: &mut dyn Shell, (this,): (ComObject,)) -> Result<Answer, Halt> {
    object::<Stored>(state, this)?;
    Ok(Answer::new(S_OK))
}

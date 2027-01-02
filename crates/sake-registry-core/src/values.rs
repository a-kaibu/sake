//! 値を読み書きする関数 (`RegQueryValueEx`・`RegSetValueEx`・`RegDeleteValue`)。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::{self, CodePage};
use sake_kernel32_core::handles::key::KeyId;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Capacity, Hkey, Reserved, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::answers::{Buffer, Delivery, Reading, delivery, read_as};
use crate::cases::RegistryCase;
use crate::classes::Target;
use crate::keys::{Need, Unusable, Form, Keys, Opened, Stop, finish, len32, lost, refused};
use crate::tree::{Data, Node, REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ, TextKind, Value};

/// 値の種類・中身・大きさの受け取り先。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Receivers {
    /// 種類。
    pub(crate) kind: Va,
    /// 中身。
    pub(crate) data: Va,
    /// 大きさ。
    pub(crate) size: Va,
}

impl Keys<'_> {
    /// 番地 `at` の、大きさが `*size` の入れ物 (NULL なら大きさ 0 で、`size` に触れない)。
    pub(crate) fn buffer(&mut self, at: Va, size: Va) -> Result<Buffer, Halt> {
        let capacity = if at.get() == 0 { 0 } else { self.argument(size)? };
        Ok(Buffer { at, capacity })
    }

    /// 大きさ `capacity` の入れ物 `data` へ中身 `bytes` を書く。`under` は入れ物に入るときだけ先に書くので、`bytes` の後ろに残る。
    pub(crate) fn put_contents(&mut self, Buffer { at: data, capacity }: Buffer, under: Option<&[u8]>, bytes: &[u8]) -> Result<(), Halt> {
        if let Some(under) = under
            && len32(under.len()).is_ok_and(|len| len <= capacity)
        {
            self.put_bytes(data, under)?;
        }
        self.put_bytes(data, bytes)
    }

    /// 値が無いときの受け取り先: 種類を 0 にして、入れ物が無ければ大きさも 0 にする。
    pub(crate) fn put_absent(&mut self, Receivers { kind, data, size }: Receivers) -> Result<(), Halt> {
        self.put(kind, 0)?;
        if data.get() == 0 { self.put(size, 0) } else { Ok(()) }
    }
}

/// `node` の値 `name`。無いと測った値は `None`。
///
/// # Errors
///
/// 在るか測っていない値。
pub(crate) fn found<'a>(node: &'a Node, name: &[u16]) -> Result<Option<&'a Value>, Halt> {
    match node.named(name) {
        None if !node.known_absent(name) => Err(refused(RegistryCase::WindowsKeyValuesAndOrder)),
        found => Ok(found),
    }
}

/// `RegQueryValueEx(キー, 名前, reserved, 種類, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: reserved、大きさの無い受け取り先、測っていないハンドル、在るか測っていない値、KEY_QUERY_VALUE の無いハンドル、[`read_as`] の拒む値、
///   読めない・書けない引数
/// - 後: 無い値は `*種類` を 0 にして (受け取り先が NULL なら `*大きさ` も 0 にして) ERROR_FILE_NOT_FOUND。在る値は `*種類` を書き、受け取り先が
///   NULL なら `*大きさ` に大きさを書いて 0。大きさが足りなければ `*大きさ` に大きさを書いて ERROR_MORE_DATA。足りれば中身 ([`Reading::under`]
///   が入れ物に入るならその上に) と大きさを書いて 0 @test(what_is_set_is_queried) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_query_value_ex<F: Form>(mut keys: Keys<'_>, (key, name, reserved, kind, data, size): (Hkey, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    if reserved.get() != 0 {
        return Err(refused(RegistryCase::Reserved));
    }
    finish(query(&mut keys, F::ENCODING, (key, name), Receivers { kind, data, size }))
}

/// [`reg_query_value_ex`] の中身。
fn query(keys: &mut Keys<'_>, chars: Encoding, (key, name): (Hkey, Va), to: Receivers) -> Result<(), Stop> {
    if to.data.get() != 0 && to.size.get() == 0 {
        return Err(refused(RegistryCase::SizelessOut).into());
    }
    let name = keys.name(chars, name)?;
    let Opened { at, .. } = match keys.lookup(key, Need::Query)? {
        Ok(opened) => opened,
        Err(refusal @ Unusable::Refused(_)) => {
            keys.put_absent(to)?;
            return Err(Stop::Told(refusal.error()));
        }
        Err(Unusable::NotAKey) => return Err(Stop::Told(WinError::INVALID_HANDLE)),
    };
    let Some(value) = keys.value(at, &name)?.cloned() else {
        keys.put_absent(to)?;
        return Err(Stop::Told(WinError::FILE_NOT_FOUND));
    };
    let Reading { kind, bytes, under } = read_as(chars, keys.code_page, &value.data)?;
    keys.put(to.kind, kind)?;
    let needed = len32(bytes.len())?;
    let buffer = keys.buffer(to.data, to.size)?;
    match delivery(to.size, buffer, needed) {
        Delivery::Kind => return Ok(()),
        Delivery::Size => {}
        Delivery::More => {
            keys.put(to.size, needed)?;
            return Err(Stop::Told(WinError::MORE_DATA));
        }
        Delivery::Contents => keys.put_contents(buffer, under.as_deref(), &bytes)?,
    }
    Ok(keys.put(to.size, needed)?)
}

/// 版 `chars` で書く文字列の UTF-16 の単位 (終わりの 0 も含めたまま)。
fn text_units(chars: Encoding, code_page: CodePage, bytes: &[u8]) -> Result<Vec<u16>, Halt> {
    match chars {
        Encoding::Ansi => codepage::wide(bytes, code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleString)),
        Encoding::Wide => match bytes.as_chunks::<2>() {
            (pairs, []) => Ok(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()),
            _ => Err(refused(RegistryCase::OddStringBytes)),
        },
    }
}

/// 版 `chars` で種類 `kind` の値に書く中身。
fn stored_of(chars: Encoding, code_page: CodePage, ValueType(kind): ValueType, bytes: Vec<u8>) -> Result<Data, Halt> {
    let text = match kind {
        REG_SZ => TextKind::Plain,
        REG_EXPAND_SZ => TextKind::Expand,
        REG_MULTI_SZ => TextKind::Multi,
        _ => return Ok(Data::Bytes(kind, bytes)),
    };
    Ok(Data::Text(text, text_units(chars, code_page, &bytes)?))
}

/// `key` の値を書き換えるキーを借りる。`named` は消す値の名前 (重ねたキーは、その値を持つ側)。
///
/// # Errors
///
/// キーでないハンドルは ERROR_INVALID_HANDLE、KEY_SET_VALUE の無いハンドルは ERROR_ACCESS_DENIED。Windows の持つキーで止まる。
fn writable<'a>(keys: &'a mut Keys<'_>, key: Hkey, named: Option<&[u16]>) -> Result<(&'a mut Node, KeyId), Stop> {
    let Opened { at, .. } = keys.opened(key, Need::Set)?;
    let id = match named {
        Some(name) => keys.holding(at, name)?,
        None => Keys::written_key(at)?,
    };
    keys.whole(Target::Key(id))?;
    Ok((keys.registry.node_mut(id).ok_or(lost())?, id))
}

/// `RegSetValueEx(キー, 名前, reserved, 種類, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: reserved、読めない引数、A 版の変換できない文字列、W 版の奇数のバイトの文字列、Windows の持つキー
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。KEY_SET_VALUE の無いハンドルは何も書かずに ERROR_ACCESS_DENIED (guest/regw.golden の
///   set.readonly)、キーでないハンドルは ERROR_INVALID_HANDLE @test(what_is_set_is_queried) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_set_value_ex<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Answer, Halt> {
    finish(set(&mut keys, F::ENCODING, args))
}

/// [`reg_set_value_ex`] の中身。
fn set(keys: &mut Keys<'_>, chars: Encoding, (key, name, reserved, kind, data, size): (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<(), Stop> {
    if reserved.0 != 0 {
        return Err(refused(RegistryCase::Reserved).into());
    }
    let name = keys.name(chars, name)?;
    let bytes = keys.bytes(data, size.0)?;
    let stored = stored_of(chars, keys.code_page, kind, bytes)?;
    let (node, id) = writable(keys, key, None)?;
    node.values.store(name, stored);
    keys.registry.touch(id, keys.now);
    Ok(())
}

/// `RegDeleteValue(キー, 名前)`。
///
/// # 契約
/// - 拒む: 読めない名前、Windows の持つキー
/// - 後: 値を除いて 0。無ければ ERROR_FILE_NOT_FOUND で、キーを書いたことにしない。KEY_SET_VALUE の無いハンドルは ERROR_ACCESS_DENIED、
///   キーでないハンドルは ERROR_INVALID_HANDLE @test(what_is_set_is_queried) @test(sake::guests registry::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_delete_value<F: Form>(mut keys: Keys<'_>, args: (Hkey, Va)) -> Result<Answer, Halt> {
    finish(delete(&mut keys, F::ENCODING, args))
}

/// [`reg_delete_value`] の中身。
fn delete(keys: &mut Keys<'_>, chars: Encoding, (key, name): (Hkey, Va)) -> Result<(), Stop> {
    let name = keys.name(chars, name)?;
    let (node, id) = writable(keys, key, Some(&name))?;
    if !node.values.forget(&name) {
        return Err(Stop::Told(WinError::FILE_NOT_FOUND));
    }
    keys.registry.touch(id, keys.now);
    Ok(())
}

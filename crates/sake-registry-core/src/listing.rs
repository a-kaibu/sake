//! キーの下のキーと値を番号で並べる関数。子のキーは大文字にした名前の順、値は作った順 (guest/regenum.golden)。

#[cfg(test)]
mod tests;

use sake_winapi::encoding::Encoding;
use sake_num::host_len;
use sake_winapi::args::{Capacity, Hkey, Index};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::text::ascii;
use sake_winapi::step::{Answer, Halt};

use crate::answers::{Reading, Room, Slot, le_bytes, name_room, read_as, unit_of, value_slot};
use crate::cases::RegistryCase;
use crate::keys::{Form, Keys, Opened, Stop, finish, len32, refused};
use crate::values::Receivers;

/// ERROR_NO_MORE_ITEMS
const NO_MORE_ITEMS: WinError = WinError::code::<259>();

/// 版の文字の並びにした名前。
struct Spelled {
    chars: Encoding,
    /// 終わりの 0 を除く文字の数。
    length: u32,
    /// 終わりの 0 を除くバイト。
    bytes: Vec<u8>,
}

/// `name` を版 `chars` の文字の並びにする。
fn spelled(chars: Encoding, name: &[u16]) -> Result<Spelled, Halt> {
    let bytes = match chars {
        Encoding::Ansi => ascii(name).ok_or_else(|| refused(RegistryCase::NonAsciiName))?,
        Encoding::Wide => le_bytes(name),
    };
    Ok(Spelled { chars, length: len32(name.len())?, bytes })
}

/// 名前と 0 を、`room` 文字の入れ物の `at` へ書く。全部が入らなければ ERROR_MORE_DATA。
fn put_name(keys: &mut Keys<'_>, at: Va, room: Capacity, Spelled { chars, length, bytes }: &Spelled) -> Result<(), Stop> {
    let unit = unit_of(*chars);
    match name_room(*chars, room, *length) {
        Room::Short => {}
        Room::Cut => {
            let kept = bytes.iter().copied().take(bytes.len().saturating_sub(1)).collect::<Vec<_>>();
            keys.put_bytes(at, &unit.terminated(&kept))?;
        }
        Room::Fits => return Ok(keys.put_bytes(at, &unit.terminated(bytes))?),
    }
    Err(Stop::Told(WinError::MORE_DATA))
}

/// キー `key` の番号 `index` の子の名前と、最後に書いた時刻。
fn child_at(keys: &mut Keys<'_>, key: Hkey, index: Index) -> Result<(Vec<u16>, Option<u64>), Stop> {
    let Opened { id, rights } = keys.opened(key)?;
    let node = keys.whole(id)?;
    if !rights.enumerate() {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    let child = node.children.values().nth(host_len(index.0)).ok_or(Stop::Told(NO_MORE_ITEMS))?;
    let node = keys.node(*child)?;
    Ok((node.name.clone(), node.written))
}

/// `RegEnumKey(キー, 番号, 名前, 文字数)`。
///
/// # 契約
/// - 拒む: Windows の持つキー、書けない受け取り先、A 版の ASCII でない名前
/// - 後: 番号の子の名前を書いて 0。入らなければ ERROR_MORE_DATA ([`name_room`])、番号の子が無ければ ERROR_NO_MORE_ITEMS、KEY_ENUMERATE_SUB_KEYS
///   の無いハンドルは ERROR_ACCESS_DENIED @test(children_are_listed_in_upper_case_order) @test(sake::guests regenum::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_enum_key<F: Form>(mut keys: Keys<'_>, args: (Hkey, Index, Va, Capacity)) -> Result<Answer, Halt> {
    finish(enum_key(&mut keys, F::ENCODING, args))
}

/// [`reg_enum_key`] の中身。
fn enum_key(keys: &mut Keys<'_>, chars: Encoding, (key, index, name, room): (Hkey, Index, Va, Capacity)) -> Result<(), Stop> {
    let (child, _) = child_at(keys, key, index)?;
    put_name(keys, name, room, &spelled(chars, &child)?)
}

/// `RegEnumKeyEx` の引数。
type KeyExArgs = (Hkey, Index, Va, Va, Va, Va, Va, Va);

/// `RegEnumKeyEx(キー, 番号, 名前, 文字数, reserved, クラス, クラスの文字数, 時刻)`。
///
/// # 契約
/// - 拒む: Windows の持つキー、読めない・書けない引数、A 版の ASCII でない名前
/// - 後: 子のキーのクラスは空 (クラスのあるキーは作れない)。名前の入れ物が NULL なら、A 版は access violation、W 版は ERROR_MORE_DATA。クラスの
///   入れ物が足りないとき、W 版は名前も書かず、A 版は名前と長さを書いてから ERROR_MORE_DATA @test(children_are_listed_in_upper_case_order) @test(sake::guests regenum::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、A 版の NULL の入れ物の [`Halt::Fault`]。
pub fn reg_enum_key_ex<F: Form>(mut keys: Keys<'_>, args: KeyExArgs) -> Result<Answer, Halt> {
    finish(enum_key_ex(&mut keys, F::ENCODING, args))
}

/// [`reg_enum_key_ex`] の中身。
fn enum_key_ex(keys: &mut Keys<'_>, chars: Encoding, (key, index, name, len, reserved, class, class_len, time): KeyExArgs) -> Result<(), Stop> {
    if reserved.get() != 0 || len.get() == 0 || (class.get() != 0 && class_len.get() == 0) {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let (child, written) = child_at(keys, key, index)?;
    let child = spelled(chars, &child)?;
    let room = Capacity(keys.argument(len)?);
    keys.put_time(time, written)?;
    if name.get() == 0 {
        if chars == Encoding::Ansi {
            keys.guest.write(name, &child.bytes)?;
        }
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    let class_room = if class_len.get() == 0 { 0 } else { keys.argument(class_len)? };
    if class.get() != 0 && class_room == 0 && chars == Encoding::Wide {
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    put_name(keys, name, room, &child)?;
    keys.put(len, child.length)?;
    if class.get() != 0 {
        put_name(keys, class, Capacity(class_room), &spelled(chars, &[])?)?;
    }
    Ok(keys.put(class_len, 0)?)
}

/// `RegEnumValue` の引数。
type ValueArgs = (Hkey, Index, Va, Va, Va, Va, Va, Va);

/// `RegEnumValue(キー, 番号, 名前, 文字数, reserved, 種類, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: 値を測っていない Windows の持つキー、読めない・書けない引数、A 版の ASCII でない名前か文字列
/// - 後: 番号の値の名前・種類・中身・大きさを書いて 0。名前か中身が入らなければ ERROR_MORE_DATA。番号の値が無ければ ERROR_NO_MORE_ITEMS で、
///   W 版は種類 (と中身の入れ物が無ければ大きさ) を 0 にし、A 版は何も書かない @test(values_are_listed_as_made) @test(sake::guests regenum::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_enum_value<F: Form>(mut keys: Keys<'_>, args: ValueArgs) -> Result<Answer, Halt> {
    finish(enum_value(&mut keys, F::ENCODING, args))
}

/// [`reg_enum_value`] の中身。
fn enum_value(keys: &mut Keys<'_>, chars: Encoding, (key, index, name, len, reserved, kind, data, size): ValueArgs) -> Result<(), Stop> {
    if reserved.get() != 0 || name.get() == 0 || len.get() == 0 || (data.get() != 0 && size.get() == 0) {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let Opened { id, rights } = keys.opened(key)?;
    let node = keys.valued(id)?;
    if !rights.query() {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    let Some(value) = node.values.get(host_len(index.0)) else {
        if chars == Encoding::Wide {
            keys.put_absent(Receivers { kind, data, size })?;
        }
        return Err(Stop::Told(NO_MORE_ITEMS));
    };
    let named = spelled(chars, &value.name)?;
    let Reading { kind: type_code, bytes, under } = read_as(chars, &value.data)?;
    let needed = len32(bytes.len())?;
    let room = Capacity(keys.argument(len)?);
    let buffer = keys.buffer(data, size)?;
    let fits = match put_name(keys, name, room, &named) {
        Ok(()) => true,
        Err(Stop::Told(_)) => false,
        Err(Stop::Halt(halt)) => return Err(halt.into()),
    };
    if fits {
        keys.put(len, named.length)?;
    }
    keys.put(kind, type_code)?;
    keys.put(size, needed)?;
    match value_slot(fits, buffer, needed) {
        Slot::More => Err(Stop::Told(WinError::MORE_DATA)),
        Slot::Sizes => Ok(()),
        Slot::Contents => Ok(keys.put_contents(buffer, under.as_deref(), &bytes)?),
    }
}

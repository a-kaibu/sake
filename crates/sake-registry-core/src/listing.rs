//! キーの下のキーと値を番号で並べる関数。子のキーは大文字にした名前の順、値は作った順 (guest/regenum.golden)。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_num::host_len;
use sake_winapi::args::{Capacity, Hkey, Index};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::answers::{Lengths, Reading, Room, Slot, name_room, narrow, read_as, unit_of, value_slot};
use crate::cases::RegistryCase;
use crate::class::{Listed, Written, listed};
use crate::keys::{Form, Keys, Need, Unusable, Opened, Stop, finish, len32, refused};
use crate::values::Receivers;

/// ERROR_NO_MORE_ITEMS
const NO_MORE_ITEMS: WinError = WinError::code::<259>();

/// 版の文字の並びにした名前。
struct Spelled {
    chars: Encoding,
    /// 名前の長さ。
    lengths: Lengths,
    /// 終わりの 0 を除く、一文字ずつのバイト。
    letters: Vec<Vec<u8>>,
}

impl Spelled {
    /// 全部の文字のバイト。
    fn bytes(&self) -> Vec<u8> {
        self.letters.concat()
    }

    /// `room` バイトより短く収まる、先頭からの文字のバイト。
    fn cut(&self, room: u32) -> Vec<u8> {
        let mut kept = Vec::new();
        for letter in &self.letters {
            if kept.len().saturating_add(letter.len()) >= host_len(room) {
                break;
            }
            kept.extend_from_slice(letter);
        }
        kept
    }
}

/// `name` を版 `chars` の文字の並びにする。
fn spelled(chars: Encoding, code_page: CodePage, name: &[u16]) -> Result<Spelled, Halt> {
    let letters: Vec<Vec<u8>> = match chars {
        Encoding::Ansi => name.iter().map(|unit| narrow(&[*unit], code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleName))).collect::<Result<_, _>>()?,
        Encoding::Wide => name.iter().map(|unit| unit.to_le_bytes().to_vec()).collect(),
    };
    let units = len32(name.len())?;
    let length = match chars {
        Encoding::Ansi => len32(letters.iter().map(Vec::len).sum())?,
        Encoding::Wide => units,
    };
    Ok(Spelled { chars, lengths: Lengths { units, length }, letters })
}

/// 名前と 0 を、`room` 文字の入れ物の `at` へ書く。全部が入らなければ ERROR_MORE_DATA。
fn put_name(keys: &mut Keys<'_>, at: Va, room: Capacity, name: &Spelled) -> Result<(), Stop> {
    let unit = unit_of(name.chars);
    match name_room(name.chars, room, name.lengths) {
        Room::Short => {}
        Room::Cut => keys.put_bytes(at, &unit.terminated(&name.cut(room.0)))?,
        Room::Fits => return Ok(keys.put_bytes(at, &unit.terminated(&name.bytes()))?),
    }
    Err(Stop::Told(WinError::MORE_DATA))
}

/// 番号で引いた子のキー。
struct Listing {
    name: Vec<u16>,
    class: Vec<u16>,
    written: Option<u64>,
}

/// 開いたキーの番号 `index` の子。
fn child_at(keys: &Keys<'_>, Opened { id, .. }: Opened, index: Index) -> Result<Listing, Stop> {
    let node = keys.whole(id)?;
    let child = node.children.ids().nth(host_len(index.0)).ok_or(Stop::Told(NO_MORE_ITEMS))?;
    let node = keys.node(child)?;
    Ok(Listing { name: node.name.clone(), class: node.class.units().to_vec(), written: node.written })
}

/// `RegEnumKey(キー, 番号, 名前, 文字数)`。
///
/// # 契約
/// - 拒む: Windows の持つキー、書けない受け取り先、A 版の変換できない名前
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
    let opened = keys.opened(key, Need::Enumerate)?;
    let child = child_at(keys, opened, index)?.name;
    put_name(keys, name, room, &spelled(chars, keys.code_page, &child)?)
}

/// `RegEnumKeyEx` の引数。
type KeyExArgs = (Hkey, Index, Va, Va, Va, Va, Va, Va);

/// `RegEnumKeyEx(キー, 番号, 名前, 文字数, reserved, クラス, クラスの文字数, 時刻)`。
///
/// # 契約
/// - 拒む: Windows の持つキー、読めない・書けない引数、A 版の変換できない名前
/// - 後: 名前の入れ物が NULL なら、A 版は access violation、W 版は ERROR_MORE_DATA。クラスの返し方は [`listed`] の通り
///   @test(sake::guests regclass::the_default_host_matches_windows) @test(children_are_listed_in_upper_case_order) @test(sake::guests regenum::the_default_host_matches_windows)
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
    let opened = match keys.lookup(key, Need::Enumerate)? {
        Ok(opened) => opened,
        Err(refusal @ Unusable::Refused(_)) => {
            if chars == Encoding::Wide {
                keys.put(class_len, 0)?;
            }
            return Err(Stop::Told(refusal.error()));
        }
        Err(Unusable::NotAKey) => return Err(Stop::Told(WinError::INVALID_HANDLE)),
    };
    let Listing { name: child, class: units, written } = child_at(keys, opened, index)?;
    let child = spelled(chars, keys.code_page, &child)?;
    let room = Capacity(keys.argument(len)?);
    keys.put_time(time, written)?;
    if name.get() == 0 {
        if chars == Encoding::Ansi {
            keys.guest.write(name, &child.bytes())?;
        }
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    let class_room = if class_len.get() == 0 { 0 } else { keys.argument(class_len)? };
    let reply = if class.get() == 0 {
        Listed { status: Ok(()), named: true, length: 0, written: Written::Nothing }
    } else {
        listed(chars, len32(units.len())?, class_room)
    };
    // A 版は、クラスを断るときも入り切らない名前の方を先に答える。
    let named = reply.named || (chars == Encoding::Ansi && name_room(chars, room, child.lengths) != Room::Fits);
    if named {
        put_name(keys, name, room, &child)?;
        keys.put(len, child.lengths.length)?;
    }
    keys.put_class(chars, class, &units, reply.written)?;
    keys.put(class_len, reply.length)?;
    reply.status.map_err(Stop::Told)
}

/// `RegEnumValue` の引数。
type ValueArgs = (Hkey, Index, Va, Va, Va, Va, Va, Va);

/// `RegEnumValue(キー, 番号, 名前, 文字数, reserved, 種類, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: 値を測っていない Windows の持つキー、読めない・書けない引数、A 版の変換できない名前か文字列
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
    let Opened { id, .. } = match keys.lookup(key, Need::Query)? {
        Ok(opened) => opened,
        Err(refusal @ Unusable::Refused(_)) => {
            if chars == Encoding::Wide {
                keys.put_absent(Receivers { kind, data, size })?;
            }
            return Err(Stop::Told(refusal.error()));
        }
        Err(Unusable::NotAKey) => return Err(Stop::Told(WinError::INVALID_HANDLE)),
    };
    let node = keys.valued(id)?;
    let Some(value) = node.values.get(host_len(index.0)) else {
        if chars == Encoding::Wide {
            keys.put_absent(Receivers { kind, data, size })?;
        }
        return Err(Stop::Told(NO_MORE_ITEMS));
    };
    let named = spelled(chars, keys.code_page, &value.name)?;
    let Reading { kind: type_code, bytes, under } = read_as(chars, keys.code_page, &value.data)?;
    let needed = len32(bytes.len())?;
    let room = Capacity(keys.argument(len)?);
    let buffer = keys.buffer(data, size)?;
    let fits = match put_name(keys, name, room, &named) {
        Ok(()) => true,
        Err(Stop::Told(_)) => false,
        Err(Stop::Halt(halt)) => return Err(halt.into()),
    };
    if fits {
        keys.put(len, named.lengths.length)?;
    }
    keys.put(kind, type_code)?;
    keys.put(size, needed)?;
    match value_slot(fits, buffer, needed) {
        Slot::More => Err(Stop::Told(WinError::MORE_DATA)),
        Slot::Sizes => Ok(()),
        Slot::Contents => Ok(keys.put_contents(buffer, under.as_deref(), &bytes)?),
    }
}

//! キーの下のキーと値を番号で並べる関数。子のキーは大文字にした名前の順、値は作った順 (guest/regenum.golden)。

use sake_advapi32_core::regget::Unit;
use super::answers::{Answer, Room, Slot, answer_of, name_room, value_slot};
use super::tree::Value;
use super::values::put_contents;
use super::{ACCESS_DENIED, INVALID_HANDLE, INVALID_PARAMETER, MORE_DATA, NO_MORE_ITEMS, Opened, SUCCESS, ansi_name, known_key, len32, put, put_bytes, read_arg, readable_key};
use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Hkey, Index, Reserved};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::{Capacity, Ctx};
use sake_kernel32::folders::Chars;
use sake::win::{Reply, state};

/// 列挙の関数。
pub static APIS: [Api; 6] = [
    api!(Advapi32, "RegEnumKeyA", portable reg_enum_key_a),
    api!(Advapi32, "RegEnumKeyW", portable reg_enum_key_w),
    api!(Advapi32, "RegEnumKeyExA", portable reg_enum_key_ex_a),
    api!(Advapi32, "RegEnumKeyExW", portable reg_enum_key_ex_w),
    api!(Advapi32, "RegEnumValueA", portable reg_enum_value_a),
    api!(Advapi32, "RegEnumValueW", portable reg_enum_value_w),
];

/// 版の文字の並びにした名前: 長さ (終わりの 0 を除く文字) と、終わりの 0 を除くバイト。
struct Spelled {
    length: u32,
    bytes: Vec<u8>,
}

/// `name` を版の文字の並びにする。
fn spelled(api: &'static str, chars: Chars, name: &[u16]) -> Result<Spelled, End> {
    let length = len32(name.len())?;
    let bytes = match chars {
        Chars::Ansi => ansi_name(api, name)?,
        Chars::Wide => sake::guest::le_bytes(name),
    };
    Ok(Spelled { length, bytes })
}

/// 名前と 0 を、`room` 文字の入れ物の `at` へ書く。全部が入れば `true`。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, Va, u32, &Spelled) -> Result<bool, End>)]
fn put_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, at: Va, room: u32, name: &Spelled) -> Result<bool, End> {
    let kept = match name_room(chars, room, name.length) {
        Room::Short => return Ok(false),
        Room::Cut => name.bytes.get(..name.bytes.len().saturating_sub(1)).ok_or(state("切り詰める名前"))?,
        Room::Fits => &name.bytes,
    };
    let text = match chars {
        Chars::Ansi => Unit::Byte,
        Chars::Wide => Unit::Word,
    }
    .terminated(kept);
    put_bytes(ctx, api, at, &text)?;
    Ok(kept.len() == name.bytes.len())
}

/// 並べるキーの番号の子。`Err` は関数の答え。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey, Index) -> Result<Result<(Vec<u16>, Option<u64>), u32>, End>)]
fn child_at(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey, index: Index) -> Result<Result<(Vec<u16>, Option<u64>), u32>, End> {
    let Some(Opened { id, rights }) = known_key(ctx, api, key)? else { return Ok(Err(INVALID_HANDLE)) };
    if !rights.enumerate() {
        return Ok(Err(ACCESS_DENIED));
    }
    let registry = &ctx.dll().registry;
    let children = &registry.node(id).ok_or(state("レジストリのキー"))?.children;
    let Some(child) = usize::try_from(index.0).ok().and_then(|index| children.values().nth(index)) else {
        return Ok(Err(NO_MORE_ITEMS));
    };
    let node = registry.node(*child).ok_or(state("レジストリの子のキー"))?;
    Ok(Ok((node.name.clone(), node.written)))
}

/// RegEnumKeyA と RegEnumKeyW。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Index, Va, Capacity)) -> Result<Reply, End>)]
fn enum_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, index, name, room): (Hkey, Index, Va, Capacity)) -> Result<Reply, End> {
    let child = match child_at(ctx, api, key, index)? {
        Ok((child, _)) => spelled(api, chars, &child)?,
        Err(refused) => return Ok(Reply::Return(refused)),
    };
    let fits = put_name(ctx, api, chars, name, room.0, &child)?;
    Ok(Reply::Return(if fits { SUCCESS } else { MORE_DATA }))
}

/// RegEnumKeyExA と RegEnumKeyExW の引数。
type KeyExArgs = (Hkey, Index, Va, Va, Va, Va, Va, Va);

/// RegEnumKeyExA と RegEnumKeyExW。子のキーのクラスは空 (クラスのあるキーは作れない)。名前の入れ物が NULL なら、A 版は
/// access violation、W 版は ERROR_MORE_DATA。クラスの入れ物が足りないとき、W 版は名前も書かず、A 版は名前と長さを書いて
/// から ERROR_MORE_DATA (guest/regenum.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, KeyExArgs) -> Result<Reply, End>)]
fn enum_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, index, name, len, reserved, class, class_len, time): KeyExArgs) -> Result<Reply, End> {
    if reserved.get() != 0 || len.get() == 0 || (class.get() != 0 && class_len.get() == 0) {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let (child, written) = match child_at(ctx, api, key, index)? {
        Ok((child, written)) => (spelled(api, chars, &child)?, written),
        Err(refused) => return Ok(Reply::Return(refused)),
    };
    let room = read_arg(ctx, api, len)?;
    if time.get() != 0 {
        let written = written.ok_or(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder))?;
        put_bytes(ctx, api, time, &written.to_le_bytes())?;
    }
    if name.get() == 0 {
        return Ok(match chars {
            Chars::Ansi => Reply::after(ctx.write_or_raise(name, &child.bytes)?, Reply::Return(MORE_DATA)),
            Chars::Wide => Reply::Return(MORE_DATA),
        });
    }
    let class_room = if class_len.get() == 0 { 0 } else { read_arg(ctx, api, class_len)? };
    let class_short = class.get() != 0 && class_room == 0;
    if (class_short && chars == Chars::Wide) || !put_name(ctx, api, chars, name, room, &child)? {
        return Ok(Reply::Return(MORE_DATA));
    }
    put(ctx, api, len, child.length)?;
    if class.get() != 0 && !put_name(ctx, api, chars, class, class_room, &Spelled { length: 0, bytes: Vec::new() })? {
        return Ok(Reply::Return(MORE_DATA));
    }
    put(ctx, api, class_len, 0)?;
    Ok(Reply::Return(SUCCESS))
}

/// RegEnumValueA と RegEnumValueW の引数。
type ValueArgs = (Hkey, Index, Va, Va, Reserved, Va, Va, Va);

/// RegEnumValueA と RegEnumValueW。番号の値が無いとき、W 版は種類 (と中身の入れ物が無ければ大きさ) を 0 にし、A 版は
/// 何も書かない (guest/regenum.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, ValueArgs) -> Result<Reply, End>)]
fn enum_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, index, name, len, reserved, kind, data, size): ValueArgs) -> Result<Reply, End> {
    if reserved.0 != 0 || name.get() == 0 || len.get() == 0 || (data.get() != 0 && size.get() == 0) {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let Some(Opened { id, rights }) = readable_key(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let values = &ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.values;
    let Some(Value { name: value_name, data: value }) = usize::try_from(index.0).ok().and_then(|index| values.get(index)) else {
        if chars == Chars::Wide {
            put(ctx, api, kind, 0)?;
            if data.get() == 0 {
                put(ctx, api, size, 0)?;
            }
        }
        return Ok(Reply::Return(NO_MORE_ITEMS));
    };
    let named = spelled(api, chars, value_name)?;
    let Answer { kind: type_code, bytes, under } = answer_of(api, chars, value)?;
    let needed = len32(bytes.len())?;
    let room = read_arg(ctx, api, len)?;
    let capacity = if data.get() == 0 { 0 } else { read_arg(ctx, api, size)? };
    let fits = put_name(ctx, api, chars, name, room, &named)?;
    if fits {
        put(ctx, api, len, named.length)?;
    }
    put(ctx, api, kind, type_code)?;
    put(ctx, api, size, needed)?;
    match value_slot(fits, data.get(), capacity, needed) {
        Slot::More => return Ok(Reply::Return(MORE_DATA)),
        Slot::Sizes => return Ok(Reply::Return(SUCCESS)),
        Slot::Contents => {}
    }
    put_contents(ctx, api, data, capacity, under, &bytes)?;
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Index, Va, Capacity)) -> Result<Reply, End>)]
fn reg_enum_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Index, Va, Capacity)) -> Result<Reply, End> {
    enum_key(ctx, "RegEnumKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Index, Va, Capacity)) -> Result<Reply, End>)]
fn reg_enum_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Index, Va, Capacity)) -> Result<Reply, End> {
    enum_key(ctx, "RegEnumKeyW", Chars::Wide, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, KeyExArgs) -> Result<Reply, End>)]
fn reg_enum_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: KeyExArgs) -> Result<Reply, End> {
    enum_key_ex(ctx, "RegEnumKeyExA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, KeyExArgs) -> Result<Reply, End>)]
fn reg_enum_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: KeyExArgs) -> Result<Reply, End> {
    enum_key_ex(ctx, "RegEnumKeyExW", Chars::Wide, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, ValueArgs) -> Result<Reply, End>)]
fn reg_enum_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: ValueArgs) -> Result<Reply, End> {
    enum_value(ctx, "RegEnumValueA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, ValueArgs) -> Result<Reply, End>)]
fn reg_enum_value_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: ValueArgs) -> Result<Reply, End> {
    enum_value(ctx, "RegEnumValueW", Chars::Wide, args)
}

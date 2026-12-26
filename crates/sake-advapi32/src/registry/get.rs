//! 値を型を絞って読む RegGetValueA と RegGetValueW。規則は guest/regget.golden。

use sake_advapi32_core::regget::{Delivery, Expanded, Fill, Shape, Sizes, Stored, Unit, delivery, filtered};
use super::answers::{Answer, answer_of};
use super::names::{Spelling, walk};
use super::tree::{Data, TextKind, Value};
use super::values::put_contents;
use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, INVALID_PARAMETER, Opened, SUCCESS, len32, put, put_bytes, read_arg, read_name, resolve};
use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Hkey, Options};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::Chars;
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent as _};

/// 値を型を絞って読む関数。
pub static APIS: [Api; 2] = [
    api!(Advapi32, "RegGetValueA", reg_get_value_a),
    api!(Advapi32, "RegGetValueW", reg_get_value_w),
];

/// RRF_NOEXPAND: REG_EXPAND_SZ を展開しない。
const NOEXPAND: u32 = 0x1000_0000;
/// RRF_ZEROONFAILURE: 失敗したら中身の入れ物を 0 で埋める。
const ZERO_ON_FAILURE: u32 = 0x2000_0000;
/// RRF_SUBKEY_WOW6464KEY と RRF_SUBKEY_WOW6432KEY。
const BOTH_VIEWS: u32 = 0x0003_0000;
/// RRF_RT_ANY
const ANY_TYPE: u32 = 0xFFFF;
/// 値の読み方。
fn read_as(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, data: &Data, flags: u32) -> Result<(u32, Stored), End> {
    let form = unit_of(chars);
    let unit = form.bytes();
    let Answer { kind, bytes, under } = answer_of(api, chars, data)?;
    let once = len32(bytes.len())?;
    let (shape, raw) = match data {
        Data::Text(TextKind::Multi, units) => (Shape::Multi, len32(units.len())?.saturating_mul(unit)),
        Data::Text(TextKind::Plain | TextKind::Expand, units) => (Shape::Text, len32(units.len())?.saturating_mul(unit)),
        Data::Bytes(..) => (Shape::Raw, once),
    };
    let step = usize::try_from(unit).map_err(|_| state("値の文字の大きさ"))?;
    let closed = bytes.len().checked_sub(step.saturating_mul(2)).and_then(|from| bytes.get(from..)).is_some_and(|tail| tail.iter().all(|byte| *byte == 0));
    // 空の文字列は UTF-16 を書かない (ANSI の 0 一つだけが入る)。
    let under = under.filter(|_| raw != 0);
    let sizes = Sizes::of(shape, form, raw, once, closed);
    let (kind, expanded) = match data {
        Data::Text(TextKind::Expand, units) if flags & NOEXPAND == 0 => {
            let text = units.iter().position(|unit| *unit == 0).and_then(|end| units.get(..end)).absent(Absent::NotFound, units);
            let text = Data::Text(TextKind::Plain, ctx.expand_environment(api, text)?);
            let Answer { kind, bytes, under: _ } = answer_of(api, chars, &text)?;
            (kind, Some(Expanded::new(form, bytes).ok_or_else(|| state("値の大きさ"))?))
        }
        Data::Text(..) | Data::Bytes(..) => (kind, None),
    };
    Ok((kind, Stored { bytes, under, sizes, expanded }))
}

/// 答える文字の形の単位。
const fn unit_of(chars: Chars) -> Unit {
    match chars {
        Chars::Ansi => Unit::Byte,
        Chars::Wide => Unit::Word,
    }
}

/// 読んだ値を入れ物 `data` (大きさ `room`、入れ物が無ければ `None`) に書いて、答える大きさと成否を返す。
fn deliver(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, value: Stored, data: Va, room: Option<u32>) -> Result<(u32, Result<(), u32>), End> {
    let Delivery { size, answer, fill } = delivery(unit_of(chars), value, room);
    if let (Some(Fill { under, stored, over }), Some(room)) = (fill, room) {
        put_contents(ctx, api, data, room, under, &stored)?;
        if let Some(over) = over {
            put_bytes(ctx, api, data, &over)?;
        }
    }
    Ok((size, answer))
}

/// RegGetValueA と RegGetValueW の引数。
type GetArgs = (Hkey, Va, Va, Options, Va, Va, Va);

/// 値の無い答え: 種類を 0 にして、入れ物が無ければ大きさも 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va, Va, Va) -> Result<(), End>)]
fn clear_receivers(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, kind: Va, data: Va, size: Va) -> Result<(), End> {
    put(ctx, api, kind, 0)?;
    if data.get() == 0 {
        put(ctx, api, size, 0)?;
    }
    Ok(())
}

/// 中身を書くまでの答え。`Ok` は書き終えた成功、`Err` は関数の失敗の値。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, GetArgs) -> Result<Result<(), u32>, End>)]
fn read_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, subkey, name, flags, kind, data, size): GetArgs) -> Result<Result<(), u32>, End> {
    let flags = flags.0;
    if (data.get() != 0 && size.get() == 0) || flags & BOTH_VIEWS == BOTH_VIEWS || flags & ANY_TYPE == 0 {
        return Ok(Err(INVALID_PARAMETER));
    }
    let subkey = read_name(ctx, api, chars, subkey)?;
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id: from, rights }) = resolve(ctx, api, key)? else {
        if subkey.is_empty() {
            clear_receivers(ctx, api, kind, data, size)?;
        }
        return Ok(Err(INVALID_HANDLE));
    };
    if subkey.is_empty() && !rights.query() {
        return Ok(Err(ACCESS_DENIED));
    }
    let Some(id) = walk(&ctx.dll().registry, api, from, &subkey, Spelling::Open)? else { return Ok(Err(FILE_NOT_FOUND)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let Some(Value { data: stored, .. }) = node.named(&name) else {
        if !node.known_absent(&name) {
            return Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder));
        }
        clear_receivers(ctx, api, kind, data, size)?;
        return Ok(Err(FILE_NOT_FOUND));
    };
    let stored = stored.clone();
    let (type_code, value) = read_as(ctx, api, chars, &stored, flags)?;
    let length = len32(value.bytes.len())?;
    put(ctx, api, kind, type_code)?;
    let mut answer = Ok(());
    if size.get() != 0 {
        let room = if data.get() == 0 { None } else { Some(read_arg(ctx, api, size)?) };
        let (needed, delivered) = deliver(ctx, api, chars, value, data, room)?;
        put(ctx, api, size, needed)?;
        answer = delivered;
    }
    // 絞りに合わない種類は、中身と大きさを読めたとおりに書いてから、他の失敗より先に断る。
    Ok(filtered(flags, type_code, length, answer))
}

/// RegGetValueA と RegGetValueW。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, GetArgs) -> Result<Reply, End>)]
fn get_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, args: GetArgs) -> Result<Reply, End> {
    let (_, _, _, flags, _, data, size) = args;
    // 失敗したときに 0 で埋める入れ物の大きさは、呼んだときの値。
    let room = if flags.0 & ZERO_ON_FAILURE != 0 && data.get() != 0 && size.get() != 0 { read_arg(ctx, api, size)? } else { 0 };
    let answer = match read_value(ctx, api, chars, args)? {
        Ok(()) => SUCCESS,
        Err(answer) => answer,
    };
    if answer != SUCCESS && room != 0 {
        put_bytes(ctx, api, data, &vec![0; usize::try_from(room).map_err(|_| state("値の入れ物の大きさ"))?])?;
    }
    Ok(Reply::Return(answer))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, GetArgs) -> Result<Reply, End>)]
fn reg_get_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: GetArgs) -> Result<Reply, End> {
    get_value(ctx, "RegGetValueA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, GetArgs) -> Result<Reply, End>)]
fn reg_get_value_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: GetArgs) -> Result<Reply, End> {
    get_value(ctx, "RegGetValueW", Chars::Wide, args)
}

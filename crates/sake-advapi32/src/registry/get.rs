//! 値を型を絞って読む RegGetValueA と RegGetValueW。規則は guest/regget.golden。

use super::answers::{Answer, answer_of};
use super::names::{Spelling, walk};
use super::tree::{Data, TextKind, Value};
use super::values::put_contents;
use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, INVALID_PARAMETER, MORE_DATA, Opened, SUCCESS, len32, put, put_bytes, read_arg, read_name, resolve};
use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Hkey, Options};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::Chars;
use sake::win::{Reply, state};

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
/// ERROR_UNSUPPORTED_TYPE
const UNSUPPORTED_TYPE: u32 = 1630;

/// 値の種類 `kind` を、絞り `flags` が許すか。
const fn allows(flags: u32, kind: u32) -> bool {
    let types = flags & ANY_TYPE;
    let bit = match kind {
        0 => 0x01,
        1 => 0x02,
        2 => 0x04,
        3 => 0x08,
        4 => 0x10,
        7 => 0x20,
        11 => 0x40,
        _ => return types == ANY_TYPE,
    };
    types & bit != 0
}

/// 読む値の中身。展開する REG_EXPAND_SZ は展開して REG_SZ にする。
#[flux_rs::spec(fn(&Ctx<Advapi32>, &str, &Data, u32) -> Result<Data, End>)]
fn read_as(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, data: &Data, flags: u32) -> Result<Data, End> {
    match data {
        Data::Text(TextKind::Expand, units) if flags & NOEXPAND == 0 => {
            let text = units.strip_suffix(&[0]).unwrap_or(units);
            Ok(Data::Text(TextKind::Plain, ctx.expand_environment(api, text)?))
        }
        Data::Text(..) | Data::Bytes(..) => Ok(data.clone()),
    }
}

/// RegGetValueA と RegGetValueW の引数。
type GetArgs = (Hkey, Va, Va, Options, Va, Va, Va);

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
        put(ctx, api, kind, 0)?;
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
        put(ctx, api, kind, 0)?;
        return Ok(Err(FILE_NOT_FOUND));
    };
    let stored = stored.clone();
    let read = read_as(ctx, api, &stored, flags)?;
    let Answer { kind: type_code, bytes, under } = answer_of(api, chars, &read)?;
    put(ctx, api, kind, type_code)?;
    // 絞りに合わない種類でも、中身と大きさは読めたとおりに書いてから断る。
    let answer = if allows(flags, type_code) { Ok(()) } else { Err(UNSUPPORTED_TYPE) };
    if size.get() == 0 {
        return Ok(answer);
    }
    let needed = len32(bytes.len())?;
    let room = if data.get() == 0 { needed } else { read_arg(ctx, api, size)? };
    put(ctx, api, size, needed)?;
    if room < needed {
        return Ok(Err(MORE_DATA));
    }
    if data.get() != 0 {
        put_contents(ctx, api, data, room, under, &bytes)?;
    }
    Ok(answer)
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

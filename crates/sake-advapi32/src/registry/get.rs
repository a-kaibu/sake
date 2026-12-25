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
/// ERROR_DATATYPE_MISMATCH
const DATATYPE_MISMATCH: u32 = 1629;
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

/// 長さ `length` の REG_BINARY が、絞り `flags` の数の幅 (RRF_RT_DWORD は 4、RRF_RT_QWORD は 8) を超えるか。
///
/// # 契約
/// - 後: 絞りが 0x18 ちょうどの 4 バイトを超える REG_BINARY か、0x48 ちょうどの 8 バイトを超える REG_BINARY なら真 (guest/regget.golden)
#[flux_rs::spec(fn(u32, u32, u32) -> bool)]
const fn too_wide(flags: u32, kind: u32, length: u32) -> bool {
    let width = match flags & ANY_TYPE {
        0x18 => 4,
        0x48 => 8,
        _ => return false,
    };
    kind == 3 && length > width
}

/// 値の形。読むときに足す終わりの 0 の数が違う。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// 文字列でない値。
    Raw,
    /// REG_SZ・REG_EXPAND_SZ。0 を一つで終える。
    Text,
    /// REG_MULTI_SZ。0 を二つで終える。
    Multi,
}

/// 値を読むときの大きさ (答える文字の形のバイト)。
#[derive(Clone, Copy)]
struct Sizes {
    /// 入れ物が無いか `threshold` に足りないときに答える大きさ。
    small: u32,
    /// 中身を入れ物に読むのに要る大きさ。
    threshold: u32,
    /// 終わりの 0 を足し切った大きさ。
    full: u32,
}

/// 形 `shape` の値の大きさ。`unit` は文字のバイト数、`raw` は書かれた長さ、`once` は終わりに 0 が無ければ一つ足した長さ、
/// `closed` は 0 が二つで終わっているか。
///
/// # 契約
/// - 後: 文字列でなければ三つとも `once`。文字列の `small` は書かれた長さに足りない 0 と形の数の 0 を足した長さ (guest/regget.golden)
#[flux_rs::spec(fn(Shape, u32, u32, u32, bool) -> Sizes)]
fn sizes(shape: Shape, unit: u32, raw: u32, once: u32, closed: bool) -> Sizes {
    let terminators: u32 = match shape {
        Shape::Raw => return Sizes { small: once, threshold: once, full: once },
        Shape::Text => 1,
        Shape::Multi => 2,
    };
    let written = if raw == 0 { 0 } else { once };
    let full = if shape == Shape::Multi && !closed { once.saturating_add(unit) } else { once };
    Sizes { small: written.saturating_add(terminators.saturating_mul(unit)), threshold: if raw == 0 { full } else { once }, full }
}

/// 展開した REG_EXPAND_SZ。
struct Expanded {
    /// 答える文字の形の、0 で終わる中身。
    bytes: Vec<u8>,
    /// 展開に要る入れ物の大きさ (ExpandEnvironmentStringsA は 1 文字多く求める)。
    needed: u32,
}

/// 読んだ値。
struct Read {
    /// 答える種類。
    kind: u32,
    /// 書かれたままの中身 (0 が無ければ一つ足してある)。
    stored: Vec<u8>,
    /// A 版の文字列で、入れ物に入るなら先に書く UTF-16。
    under: Option<Vec<u8>>,
    /// 大きさ。
    sizes: Sizes,
    /// 展開して答えるなら、その中身。
    expanded: Option<Expanded>,
}

/// 値の読み方。
fn read_as(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, data: &Data, flags: u32) -> Result<Read, End> {
    let unit: u32 = match chars {
        Chars::Ansi => 1,
        Chars::Wide => 2,
    };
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
    let sizes = sizes(shape, unit, raw, once, closed);
    let (kind, expanded) = match data {
        Data::Text(TextKind::Expand, units) if flags & NOEXPAND == 0 => {
            let text = units.split(|unit| *unit == 0).next().unwrap_or_default();
            let text = Data::Text(TextKind::Plain, ctx.expand_environment(api, text)?);
            let Answer { kind, bytes, under: _ } = answer_of(api, chars, &text)?;
            let extra: u32 = match chars {
                Chars::Ansi => 1,
                Chars::Wide => 0,
            };
            let needed = len32(bytes.len())?.saturating_add(extra);
            (kind, Some(Expanded { bytes, needed }))
        }
        Data::Text(..) | Data::Bytes(..) => (kind, None),
    };
    Ok(Read { kind, stored: bytes, under, sizes, expanded })
}

/// 読んだ値を入れ物 `data` (大きさ `room`、入れ物が無ければ `None`) に書いて、答える大きさと成否を返す。
fn deliver(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, read: Read, data: Va, room: Option<u32>) -> Result<(u32, Result<(), u32>), End> {
    let Read { kind: _, mut stored, under, sizes: Sizes { small, threshold, full }, expanded } = read;
    let grown = expanded.as_ref().map(|expanded| full.max(expanded.needed));
    let Some(room) = room else { return Ok((grown.unwrap_or(small), Ok(()))) };
    if room < threshold {
        return Ok((grown.unwrap_or(small), Err(MORE_DATA)));
    }
    if full <= room {
        stored.resize(usize::try_from(full).map_err(|_| state("値の大きさ"))?, 0);
    }
    put_contents(ctx, api, data, room, under, &stored)?;
    let Some(Expanded { bytes, needed }) = expanded else {
        return Ok((full, if full <= room { Ok(()) } else { Err(MORE_DATA) }));
    };
    if room < needed {
        // 展開の入らない入れ物は、空の文字列になる。
        let empty: &[u8] = match chars {
            Chars::Ansi => &[0],
            Chars::Wide => &[0, 0],
        };
        put_bytes(ctx, api, data, empty)?;
        return Ok((full.max(needed), Err(MORE_DATA)));
    }
    put_bytes(ctx, api, data, &bytes)?;
    Ok((full.max(len32(bytes.len())?), Ok(())))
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
    let read = read_as(ctx, api, chars, &stored, flags)?;
    let type_code = read.kind;
    let length = len32(read.stored.len())?;
    put(ctx, api, kind, type_code)?;
    let mut answer = Ok(());
    if size.get() != 0 {
        let room = if data.get() == 0 { None } else { Some(read_arg(ctx, api, size)?) };
        let (needed, delivered) = deliver(ctx, api, chars, read, data, room)?;
        put(ctx, api, size, needed)?;
        answer = delivered;
    }
    // 絞りに合わない種類は、中身と大きさを読めたとおりに書いてから、他の失敗より先に断る。
    if !allows(flags, type_code) {
        return Ok(Err(UNSUPPORTED_TYPE));
    }
    if too_wide(flags, type_code, length) {
        return Ok(Err(DATATYPE_MISMATCH));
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

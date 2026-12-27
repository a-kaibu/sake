//! キーの情報 (RegQueryInfoKey) と、副キーの名前で既定の値を読み書きする古い関数 (RegQueryValueA・RegSetValueA)。
//! 規則は guest/reginfo.golden。

use super::answers::{Answer, answer_of};
use super::names::{Spelling, walk};
use super::tree::{Data, Node, Registry, TextKind, Value};
use super::values::{put_contents, store};
use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, INVALID_PARAMETER, MORE_DATA, Opened, SUCCESS, create_path, known_key, len32, now, put, put_bytes, read_arg, read_name, resolve};
use crate::Advapi32;
use crate::cases::Advapi32Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::args::{Hkey, ValueType};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::{Capacity, Ctx};
use sake_kernel32::folders::Chars;
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent as _};

/// キーの情報と既定の値の関数。
pub static APIS: [Api; 4] = [
    api!(Advapi32, "RegQueryInfoKeyA", portable reg_query_info_key_a),
    api!(Advapi32, "RegQueryInfoKeyW", portable reg_query_info_key_w),
    api!(Advapi32, "RegQueryValueA", portable reg_query_value_a),
    api!(Advapi32, "RegSetValueA", portable reg_set_value_a),
];

/// REG_SZ
const REG_SZ: u32 = 1;
/// ERROR_INVALID_DATA: 文字列でない既定の値を RegQueryValueA で読む。
const INVALID_DATA: u32 = 13;

/// キーの数と長さの最大。名前は文字、値の中身はバイト。
struct Totals {
    keys: u32,
    longest_key: u32,
    values: u32,
    longest_value: u32,
    longest_data: u32,
}

/// `node` の子と値を数える。
fn totals(registry: &Registry, api: &'static str, node: &Node) -> Result<Totals, End> {
    let mut longest_key = 0;
    for child in node.children.values() {
        longest_key = longest_key.max(registry.node(*child).ok_or(state("レジストリの子のキー"))?.name.len());
    }
    let mut longest_data = 0;
    for value in &node.values {
        longest_data = longest_data.max(answer_of(api, Chars::Wide, &value.data)?.bytes.len());
    }
    let longest_value = node.values.iter().map(|value| value.name.len()).max().absent(Absent::Empty, 0);
    Ok(Totals { keys: len32(node.children.len())?, longest_key: len32(longest_key)?, values: len32(node.values.len())?, longest_value: len32(longest_value)?, longest_data: len32(longest_data)? })
}

/// RegQueryInfoKeyA と RegQueryInfoKeyW の引数。
type InfoArgs = (Hkey, Va, Va, Va, Va, Va, Va, Va, Va, Va, Va, Va);

/// RegQueryInfoKeyA と RegQueryInfoKeyW。クラスは空 (クラスのあるキーは作れない)。値の中身の最大は、どちらの版も
/// UTF-16 で持つ大きさ。キーでないハンドルは、NULL でなければ受け取り先の全てを 0 にする (guest/reginfo.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, InfoArgs) -> Result<Reply, End>)]
fn query_info(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, class, class_len, reserved, keys, longest_key, longest_class, values, longest_value, longest_data, security, time): InfoArgs) -> Result<Reply, End> {
    if reserved.get() != 0 || (class.get() != 0 && class_len.get() == 0) {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    if security.get() != 0 {
        return Err(unsupported(api, Advapi32Case::SecurityDescriptorSize));
    }
    let counted = [keys, longest_key, longest_class, values, longest_value, longest_data];
    let zeros = [class_len, keys, longest_key, longest_class, values, longest_value, longest_data];
    let Some(Opened { id, rights }) = known_key(ctx, api, key)? else {
        if key.0 != 0 {
            for receiver in zeros {
                put(ctx, api, receiver, 0)?;
            }
            if time.get() != 0 {
                put_bytes(ctx, api, time, &[0; 8])?;
            }
        }
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if !rights.query() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let registry = &ctx.dll().registry;
    let node = registry.node(id).ok_or(state("レジストリのキー"))?;
    let written = node.written;
    let totals = totals(registry, api, node)?;
    if class_len.get() != 0 {
        if class.get() != 0 && read_arg(ctx, api, class_len)? > 0 {
            let terminator: &[u8] = match chars {
                Chars::Ansi => &[0],
                Chars::Wide => &[0, 0],
            };
            put_bytes(ctx, api, class, terminator)?;
        }
        put(ctx, api, class_len, 0)?;
    }
    let counts = [totals.keys, totals.longest_key, 0, totals.values, totals.longest_value, totals.longest_data];
    for (receiver, count) in counted.into_iter().zip(counts) {
        put(ctx, api, receiver, count)?;
    }
    if time.get() != 0 {
        let written = written.ok_or(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder))?;
        put_bytes(ctx, api, time, &written.to_le_bytes())?;
    }
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, InfoArgs) -> Result<Reply, End>)]
fn reg_query_info_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: InfoArgs) -> Result<Reply, End> {
    query_info(ctx, "RegQueryInfoKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, InfoArgs) -> Result<Reply, End>)]
fn reg_query_info_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: InfoArgs) -> Result<Reply, End> {
    query_info(ctx, "RegQueryInfoKeyW", Chars::Wide, args)
}

/// `node` の既定の値を RegQueryValueA で読むときの中身と、関数の答え。値が無ければ空の文字列。
fn default_value(node: &Node) -> Result<(Answer, u32), End> {
    const API: &str = "RegQueryValueA";
    let Some(Value { data, .. }) = node.named(&[]) else {
        return if node.known_absent(&[]) { Ok((Answer { kind: REG_SZ, bytes: vec![0], under: None }, SUCCESS)) } else { Err(unsupported(API, Advapi32Case::WindowsKeyValuesAndOrder)) };
    };
    let answer = if matches!(data, Data::Text(..)) { SUCCESS } else { INVALID_DATA };
    Ok((answer_of(API, Chars::Ansi, data)?, answer))
}

/// `RegQueryValueA(キー, 副キー, 中身, 大きさ)`: 副キー (空か NULL ならキー自身) の既定の値の文字列。文字列でなくても中身と
/// 大きさは書いて、ERROR_INVALID_DATA (guest/reginfo.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_query_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, data, size): (Hkey, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "RegQueryValueA";
    if data.get() != 0 && size.get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = read_name(ctx, API, Chars::Ansi, name)?;
    let Some(Opened { id: from, rights }) = resolve(ctx, API, key)? else {
        if data.get() == 0 {
            put(ctx, API, size, 0)?;
        }
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if name.is_empty() && !rights.query() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let Some(id) = walk(&ctx.dll().registry, API, from, &name, Spelling::Open)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let (Answer { bytes, under, .. }, answer) = default_value(node)?;
    if size.get() == 0 {
        return Ok(Reply::Return(answer));
    }
    let needed = len32(bytes.len())?;
    let room = if data.get() == 0 { needed } else { read_arg(ctx, API, size)? };
    put(ctx, API, size, needed)?;
    if room < needed {
        return Ok(Reply::Return(MORE_DATA));
    }
    if data.get() != 0 {
        put_contents(ctx, API, data, room, under, &bytes)?;
    }
    Ok(Reply::Return(answer))
}

/// `RegSetValueA(キー, 副キー, 種類, 文字列, 大きさ)`: 副キーを (無ければ作って) 開き、既定の値に文字列を書く。大きさの
/// 引数は使わない。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, ValueType, Va, Capacity)) -> Result<Reply, End>)]
fn reg_set_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, kind, data, _size): (Hkey, Va, ValueType, Va, Capacity)) -> Result<Reply, End> {
    const API: &str = "RegSetValueA";
    if kind.0 != REG_SZ || data.get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = read_name(ctx, API, Chars::Ansi, name)?;
    let text = abi::read_name(ctx.process(), ctx.env(), data, usize::from(u16::MAX), unsupported(API, Advapi32Case::UnreadableArgs)).or_unsupported(API, Advapi32Case::UnreadableArgs)?;
    if !text.is_ascii() {
        return Err(unsupported(API, Advapi32Case::NonAsciiString));
    }
    let Some(Opened { id: from, rights }) = resolve(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if name.is_empty() && !rights.set() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let now = now(ctx);
    let registry = &mut ctx.dll_mut().registry;
    let at = if name.is_empty() { from } else { create_path(registry, API, from, &name, now)?.0 };
    let mut units: Vec<u16> = text.into_iter().map(u16::from).collect();
    units.push(0);
    let stored = Data::Text(TextKind::Plain, units);
    let node = registry.node_mut(at).ok_or(state("レジストリのキー"))?;
    store(&mut node.values, Vec::new(), stored);
    registry.touch(at, now);
    Ok(Reply::Return(SUCCESS))
}

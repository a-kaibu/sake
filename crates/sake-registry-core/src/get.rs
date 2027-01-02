//! 値を型を絞って読む RegGetValueA と RegGetValueW。規則は guest/regget.golden。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{Hkey, Options};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::answers::{Buffer, Reading, read_as, unit_of};
use crate::keys::{Need, Form, Keys, Stop, finish, len32};
use crate::regget::{Delivery, Expanded, Fill, Filter, Lengths, Shape, Sizes, Stored, ValueKind, delivery, filtered};
use crate::tree::{Data, TextKind};
use crate::values::Receivers;

/// RRF_NOEXPAND: REG_EXPAND_SZ を展開しない。
const NOEXPAND: u32 = 0x1000_0000;
/// RRF_ZEROONFAILURE: 失敗したら中身の入れ物を 0 で埋める。
const ZERO_ON_FAILURE: u32 = 0x2000_0000;
/// RRF_SUBKEY_WOW6464KEY と RRF_SUBKEY_WOW6432KEY。
const BOTH_VIEWS: u32 = 0x0003_0000;
/// RRF_RT_ANY
const ANY_TYPE: u32 = 0xFFFF;

/// レジストリに加えて、プロセスの環境変数を引ける口。
pub trait Expanding {
    /// レジストリの関数が借りるもの。
    fn keys(&mut self) -> Keys<'_>;

    /// `text` の `%名前%` を環境変数の値に替えた文字。
    ///
    /// # Errors
    ///
    /// 扱わない文字。
    fn expanded(&mut self, text: &[u16]) -> Result<Vec<u16>, Halt>;
}

/// `RegGetValue` の引数。
type GetArgs = (Hkey, Va, Va, Options, Va, Va, Va);

/// RegGetValue の読む中身: 大きさ 0 の文字列も、他の関数と違って 0 で終わらせる。
fn closed(chars: Encoding, code_page: CodePage, data: &Data) -> Result<Reading, Halt> {
    let mut reading = read_as(chars, code_page, data)?;
    if matches!(data, Data::Text(..)) && reading.bytes.is_empty() {
        reading.bytes = unit_of(chars).terminated(&[]);
    }
    Ok(reading)
}

/// `data` を版 `chars` で読んだ種類と中身。展開する文字列は展開した中身も持つ。
fn stored_of(state: &mut dyn Expanding, chars: Encoding, data: &Data, expands: bool) -> Result<(u32, Stored), Halt> {
    let unit = unit_of(chars);
    let Reading { kind, bytes, under } = closed(chars, state.keys().code_page, data)?;
    let once = len32(bytes.len())?;
    let (shape, raw) = match data {
        Data::Text(TextKind::Multi, units) => (Shape::Multi, unit.length(len32(units.len())?)),
        Data::Text(TextKind::Plain | TextKind::Expand, units) => (Shape::Text, unit.length(len32(units.len())?)),
        Data::Bytes(..) => (Shape::Raw, once),
    };
    let sizes = Sizes::of(shape, unit, Lengths { raw, once }, unit.closed(&bytes));
    let (kind, expanded) = match data {
        Data::Text(TextKind::Expand, units) if expands => {
            let text = units.split(|unit| *unit == 0).next().absent(Absent::Empty, &[]);
            let text = Data::Text(TextKind::Plain, state.expanded(text)?);
            let Reading { kind, bytes, .. } = closed(chars, state.keys().code_page, &text)?;
            len32(bytes.len())?;
            (kind, Expanded::new(unit, bytes))
        }
        Data::Text(..) | Data::Bytes(..) => (kind, None),
    };
    // 空の文字列は UTF-16 を書かない (ANSI の 0 一つだけが入る)。
    let under = if raw == 0 { None } else { under };
    Ok((kind, Stored { bytes, under, sizes, expanded }))
}

/// 中身を書くまでの答え。
fn read(state: &mut dyn Expanding, chars: Encoding, (key, subkey, name, flags, kind, data, size): GetArgs) -> Result<(), Stop> {
    let flags = flags.0;
    if (data.get() != 0 && size.get() == 0) || flags & BOTH_VIEWS == BOTH_VIEWS || flags & ANY_TYPE == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let to = Receivers { kind, data, size };
    let mut keys = state.keys();
    let subkey = keys.name(chars, subkey)?;
    let name = keys.name(chars, name)?;
    let need = if subkey.is_empty() { Need::Query } else { Need::Nothing };
    let opened = match keys.lookup(key, need)? {
        Ok(opened) => opened,
        Err(unusable) => {
            if subkey.is_empty() {
                keys.put_absent(to)?;
            }
            return Err(Stop::Told(unusable.error()));
        }
    };
    let below = keys.below(opened, &subkey)?;
    let Some(stored) = keys.value(below, &name)?.map(|value| value.data.clone()) else {
        keys.put_absent(to)?;
        return Err(Stop::Told(WinError::FILE_NOT_FOUND));
    };
    let (kind, value) = stored_of(state, chars, &stored, flags & NOEXPAND == 0)?;
    let length = len32(value.bytes.len())?;
    let mut keys = state.keys();
    keys.put(to.kind, kind)?;
    let answer = deliver(&mut keys, chars, value, to)?;
    // 絞りに合わない種類は、中身と大きさを読めたとおりに書いてから、他の失敗より先に断る。
    filtered(Filter(flags), ValueKind(kind), length, answer).map_err(Stop::Told)
}

/// 読んだ値を受け取り先に書いて、その成否を返す。
fn deliver(keys: &mut Keys<'_>, chars: Encoding, value: Stored, to: Receivers) -> Result<Result<(), WinError>, Halt> {
    if to.size.get() == 0 {
        return Ok(Ok(()));
    }
    let room = if to.data.get() == 0 { None } else { Some(keys.argument(to.size)?) };
    let Delivery { size, answer, fill } = delivery(unit_of(chars), value, room);
    if let (Some(Fill { under, stored, over }), Some(room)) = (fill, room) {
        keys.put_contents(Buffer { at: to.data, capacity: room }, under.as_deref(), &stored)?;
        if let Some(over) = over {
            keys.put_bytes(to.data, &over)?;
        }
    }
    keys.put(to.size, size)?;
    Ok(answer)
}

/// `RegGetValue(キー, 副キー, 名前, 旗, 種類, 中身, 大きさ)`。
///
/// # 契約
/// - 拒む: 読めない・書けない引数、[`crate::names::walk`] の拒む副キー、在るか測っていない値、読めない文字の値
/// - 後: 値を種類で絞って読む。失敗して RRF_ZEROONFAILURE があれば、呼んだときの大きさの入れ物を 0 で埋める @test(a_failure_zeroes_the_buffer) @test(sake::guests regget::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_get_value<F: Form, E: Expanding>(mut state: E, args: GetArgs) -> Result<Answer, Halt> {
    finish(get(&mut state, F::ENCODING, args))
}

/// [`reg_get_value`] の中身。
fn get(state: &mut dyn Expanding, chars: Encoding, args: GetArgs) -> Result<(), Stop> {
    let (_, _, _, flags, _, data, size) = args;
    // 失敗したときに 0 で埋める入れ物の大きさは、呼んだときの値。
    let zeroes = flags.0 & ZERO_ON_FAILURE != 0 && data.get() != 0 && size.get() != 0;
    let room = if zeroes { state.keys().argument(size)? } else { 0 };
    let done = read(state, chars, args);
    if matches!(done, Err(Stop::Told(_))) && room != 0 {
        state.keys().put_bytes(data, &vec![0; host_len(room)])?;
    }
    done
}

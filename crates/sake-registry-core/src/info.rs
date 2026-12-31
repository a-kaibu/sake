//! キーの情報 (RegQueryInfoKey) と、副キーの名前で既定の値を読み書きする古い関数 (RegQueryValueA・RegSetValueA)。
//! 規則は guest/reginfo.golden。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::{self, CodePage};
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Capacity, Hkey, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::answers::{Buffer, Reading, read_as, unit_of};
use crate::cases::RegistryCase;
use crate::create::create_path;
use crate::keys::{Form, Keys, Opened, Stop, finish, len32, lost, refused};
use crate::tree::{Data, Node, REG_SZ, Registry, TextKind};
use crate::values::found;

/// 既定の値の文字列の長さの上限 (バイト)。
const LONGEST: usize = 0x1_0000;

/// キーの数と長さの最大。名前は文字、値の中身はバイト。
struct Totals {
    keys: u32,
    longest_key: u32,
    values: u32,
    longest_value: u32,
    longest_data: u32,
}

/// `node` の子と値を数える。
fn totals(registry: &Registry, code_page: CodePage, node: &Node) -> Result<Totals, Halt> {
    let mut longest_key = 0;
    for child in node.children.values() {
        longest_key = longest_key.max(registry.node(*child).ok_or(lost())?.name.len());
    }
    let mut longest_data = 0;
    for value in &node.values {
        longest_data = longest_data.max(read_as(Encoding::Wide, code_page, &value.data)?.bytes.len());
    }
    let longest_value = node.values.iter().map(|value| value.name.len()).max().absent(Absent::Empty, 0);
    Ok(Totals { keys: len32(node.children.len())?, longest_key: len32(longest_key)?, values: len32(node.values.len())?, longest_value: len32(longest_value)?, longest_data: len32(longest_data)? })
}

/// `RegQueryInfoKey` の引数。
type InfoArgs = (Hkey, Va, Va, Va, Va, Va, Va, Va, Va, Va, Va, Va);

/// `RegQueryInfoKey(キー, クラス, クラスの長さ, reserved, 子の数, 子の名前の最大, クラスの最大, 値の数, 値の名前の最大, 中身の最大, 記述子の大きさ, 時刻)`。
///
/// # 契約
/// - 拒む: 記述子の大きさ、Windows の持つキー、書けない受け取り先
/// - 後: クラスは空 (クラスのあるキーは作れない)。値の中身の最大は、どちらの版も UTF-16 で持つ大きさ。キーでないハンドルは、NULL でなければ
///   受け取り先の全てを 0 にして ERROR_INVALID_HANDLE @test(the_totals_count_every_child_and_value) @test(sake::guests reginfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_query_info_key<F: Form>(mut keys: Keys<'_>, args: InfoArgs) -> Result<Answer, Halt> {
    finish(query_info(&mut keys, F::ENCODING, args))
}

/// [`reg_query_info_key`] の中身。
fn query_info(keys: &mut Keys<'_>, chars: Encoding, (key, class, class_len, reserved, children, longest_key, longest_class, values, longest_value, longest_data, security, time): InfoArgs) -> Result<(), Stop> {
    if reserved.get() != 0 || (class.get() != 0 && class_len.get() == 0) {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if security.get() != 0 {
        return Err(refused(RegistryCase::SecurityDescriptorSize).into());
    }
    let counted = [children, longest_key, longest_class, values, longest_value, longest_data];
    let Some(Opened { id, rights }) = keys.resolve(key)? else {
        if key.0 != 0 {
            keys.put(class_len, 0)?;
            for receiver in counted {
                keys.put(receiver, 0)?;
            }
            keys.put_time(time, Some(0))?;
        }
        return Err(Stop::Told(WinError::INVALID_HANDLE));
    };
    let node = keys.whole(id)?;
    if !rights.query() {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    let written = node.written;
    let totals = totals(keys.registry, keys.code_page, node)?;
    if class.get() != 0 && keys.argument(class_len)? > 0 {
        keys.put_bytes(class, &unit_of(chars).terminated(&[]))?;
    }
    keys.put(class_len, 0)?;
    let counts = [totals.keys, totals.longest_key, 0, totals.values, totals.longest_value, totals.longest_data];
    for (receiver, count) in counted.into_iter().zip(counts) {
        keys.put(receiver, count)?;
    }
    Ok(keys.put_time(time, written)?)
}

impl Keys<'_> {
    /// 受け取り先 `at` に、キーを最後に書いた時刻 `written` を書く (NULL なら書かない)。
    ///
    /// # Errors
    ///
    /// 時刻を測っていない、Windows の持つキー。
    pub(crate) fn put_time(&mut self, at: Va, written: Option<u64>) -> Result<(), Halt> {
        if at.get() == 0 {
            return Ok(());
        }
        let written = written.ok_or_else(|| refused(RegistryCase::WindowsKeyValuesAndOrder))?;
        self.put_bytes(at, &written.to_le_bytes())
    }
}

/// `RegQueryValueA(キー, 副キー, 中身, 大きさ)`: 副キー (空か NULL ならキー自身) の既定の値の文字列。
///
/// # 契約
/// - 拒む: 読めない・書けない引数、[`crate::names::walk`] の拒む副キー、在るか測っていない既定の値、変換できない文字列
/// - 後: 既定の値が無ければ空の文字列。文字列でなくても中身と大きさは書いて、ERROR_INVALID_DATA @test(the_default_value_is_kept_under_a_name) @test(sake::guests reginfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_query_value_a(mut keys: Keys<'_>, args: (Hkey, Va, Va, Va)) -> Result<Answer, Halt> {
    finish(query_default(&mut keys, args))
}

/// [`reg_query_value_a`] の中身。
fn query_default(keys: &mut Keys<'_>, (key, name, data, size): (Hkey, Va, Va, Va)) -> Result<(), Stop> {
    if data.get() != 0 && size.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let name = keys.name(Encoding::Ansi, name)?;
    let Some(opened) = keys.resolve(key)? else {
        if data.get() == 0 {
            keys.put(size, 0)?;
        }
        return Err(Stop::Told(WinError::INVALID_HANDLE));
    };
    let (Reading { bytes, under, .. }, done) = match found(keys.below(opened, &name)?, &[])? {
        None => (Reading { kind: REG_SZ, bytes: vec![0], under: None }, Ok(())),
        Some(value) => (read_as(Encoding::Ansi, keys.code_page, &value.data)?, if matches!(value.data, Data::Text(..)) { Ok(()) } else { Err(Stop::Told(WinError::INVALID_DATA)) }),
    };
    if size.get() == 0 {
        return done;
    }
    let needed = len32(bytes.len())?;
    let room = if data.get() == 0 { needed } else { keys.argument(size)? };
    keys.put(size, needed)?;
    if room < needed {
        return Err(Stop::Told(WinError::MORE_DATA));
    }
    if data.get() != 0 {
        keys.put_contents(Buffer { at: data, capacity: room }, under.as_deref(), &bytes)?;
    }
    done
}

/// `RegSetValueA(キー, 副キー, 種類, 文字列, 大きさ)`: 副キーを (無ければ作って) 開き、既定の値に文字列を書く。大きさの引数は使わない。
///
/// # 契約
/// - 拒む: 読めない引数、変換できない文字列、[`create_path`] の拒む副キー
/// - 後: 既定の値が REG_SZ の文字列 (終わりの 0 を含む) になる。REG_SZ でない種類と NULL の文字列は ERROR_INVALID_PARAMETER @test(the_default_value_is_kept_under_a_name) @test(sake::guests reginfo::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reg_set_value_a(mut keys: Keys<'_>, args: (Hkey, Va, ValueType, Va, Capacity)) -> Result<Answer, Halt> {
    finish(set_default(&mut keys, args))
}

/// [`reg_set_value_a`] の中身。
fn set_default(keys: &mut Keys<'_>, (key, name, kind, data, _size): (Hkey, Va, ValueType, Va, Capacity)) -> Result<(), Stop> {
    if kind.0 != REG_SZ || data.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let name = keys.name(Encoding::Ansi, name)?;
    let text = refuse_fault(keys.guest.c_string(data, LONGEST), RegistryCase::UnreadableArgs)?.ok_or_else(|| refused(RegistryCase::UnreadableArgs))?;
    let text = codepage::wide(&text, keys.code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleString))?;
    let Opened { id: from, rights } = keys.opened(key)?;
    if name.is_empty() && !rights.set() {
        return Err(Stop::Told(WinError::ACCESS_DENIED));
    }
    let at = if name.is_empty() { from } else { create_path(keys.registry, from, &name, keys.now)?.0 };
    let units = text.into_iter().chain([0]).collect();
    keys.registry.node_mut(at).ok_or(lost())?.store(Vec::new(), Data::Text(TextKind::Plain, units));
    keys.registry.touch(at, keys.now);
    Ok(())
}

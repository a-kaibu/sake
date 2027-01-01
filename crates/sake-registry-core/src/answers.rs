//! レジストリの関数の答えの決め方 (ゲストのメモリやキーの木に触らない部分)。性質の証明は [`crate`] の proofs。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{AccessMask, Capacity, Hkey};
use sake_winapi::guest::Va;
use sake_kernel32_core::codepage::{self, CodePage};
use sake_winapi::step::Halt;

use crate::cases::RegistryCase;
use crate::keys::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, PREDEFINED_FIRST, refused};
use crate::regget::Unit;
use crate::tree::Data;

#[cfg(test)]
mod tests;

/// KEY_WOW64_64KEY
pub const KEY_WOW64_64KEY: u32 = 0x100;
/// KEY_WOW64_32KEY
pub const KEY_WOW64_32KEY: u32 = 0x200;

/// 開くキーの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    /// 渡したキーのまま (プロセスの既定の見え方)。
    Own,
    /// 64 ビットの見え方の HKEY_LOCAL_MACHINE。
    Machine64,
    /// 32 ビットの見え方の HKEY_LOCAL_MACHINE。
    Machine32,
    /// 両方の印は選べない (ERROR_INVALID_PARAMETER)。
    Both,
}

/// `access` の選ぶ、キー `key` の見え方。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE の他のキーへの印なら `None` (Windows で測っていない)
/// - 後: 印が無ければ渡したキーのまま、KEY_WOW64_32KEY と KEY_WOW64_64KEY は HKEY_LOCAL_MACHINE だけがその幅の見え方 (HKEY_CURRENT_USER はそのまま)、両方なら選べない @test(sake::guests cpukey::the_default_host_matches_windows) @kani(registry_open_answers) @test(sake::guests wincurver::the_default_host_matches_windows)
pub(crate) const fn view_of(Hkey(key): Hkey, AccessMask(access): AccessMask) -> Option<View> {
    let wide = access & KEY_WOW64_64KEY != 0;
    let narrow = access & KEY_WOW64_32KEY != 0;
    match (wide, narrow) {
        (false, false) => Some(View::Own),
        _ if !matches!(key, HKEY_CURRENT_USER | HKEY_LOCAL_MACHINE) => None,
        (true, true) => Some(View::Both),
        (true, false) | (false, true) if key == HKEY_CURRENT_USER => Some(View::Own),
        (true, false) => Some(View::Machine64),
        (false, true) => Some(View::Machine32),
    }
}

/// RegOpenKeyA の空か NULL の名前で、`*result` に書くハンドル。
///
/// # 契約
/// - 拒む: 予め決まったキー (0x80000000 以上) でなければ `None` (開いたキーの空の名前は Windows で測っていない)
/// - 後: 予め決まったキーそのもの (guest/regopen.golden の open.null_name・open.empty_name・open.user_null) @kani(registry_open_answers)
pub(crate) const fn empty_name_handle(key: u32) -> Option<u32> {
    if key >= PREDEFINED_FIRST { Some(key) } else { None }
}

/// 名前の入れ物の大きさに対して書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Room {
    /// 名前と 0 が入る。
    Fits,
    /// A 版で UTF-16 の長さは入る: 入る文字までに切った名前と 0 を書いて ERROR_MORE_DATA。
    Cut,
    /// 何も書かずに ERROR_MORE_DATA。
    Short,
}

/// 名前の長さ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lengths {
    /// UTF-16 の単位の数。
    pub(crate) units: u32,
    /// 版の文字の単位の数 (A 版はバイト、W 版は `units` と同じ)。
    pub(crate) length: u32,
}

/// 長さ `name` の名前を `room` 文字の入れ物へ書くもの。
///
/// # 契約
/// - 後: 0 まで入れば `Fits`、A 版で UTF-16 の長さ以上の大きさなら `Cut`、他は `Short` (guest/regenum.golden・guest/regansi.ja-golden) @kani(registry_open_answers)
pub(crate) const fn name_room(chars: Encoding, Capacity(room): Capacity, Lengths { units, length }: Lengths) -> Room {
    if room > length {
        Room::Fits
    } else if matches!(chars, Encoding::Ansi) && room >= units && room > 0 {
        Room::Cut
    } else {
        Room::Short
    }
}

/// 中身の受け取り先。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Buffer {
    /// 番地 (無ければ NULL)。
    pub(crate) at: Va,
    /// 入れ物の大きさ (バイト)。
    pub(crate) capacity: u32,
}

/// 列挙する値の中身の受け取り先に対する答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    /// 名前か中身が入らない (ERROR_MORE_DATA)。
    More,
    /// 中身の受け取り先が無い: 大きさだけで成功する。
    Sizes,
    /// 中身を書く。
    Contents,
}

/// 名前が入ったか `named` と、中身の受け取り先・中身の大きさ `needed` の答え。
///
/// # 契約
/// - 後: 名前が入らなければ `More`、中身の受け取り先が無ければ `Sizes`、入れ物が小さければ `More`、他は `Contents` @kani(registry_query_delivery)
pub(crate) const fn value_slot(named: bool, Buffer { at, capacity }: Buffer, needed: u32) -> Slot {
    if !named {
        Slot::More
    } else if at.get() == 0 {
        Slot::Sizes
    } else if capacity < needed {
        Slot::More
    } else {
        Slot::Contents
    }
}

/// RegQueryValueExA が、ある値について種類の他に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// 何も書かない (大きさの受け取り先が無い)。
    Kind,
    /// 大きさだけを書いて成功する (中身の受け取り先が無い)。
    Size,
    /// 入れ物が足りないので、大きさだけを書いて ERROR_MORE_DATA。
    More,
    /// 中身と大きさを書く。
    Contents,
}

/// ある値の RegQueryValueExA が書くもの (大きさの受け取り先の番地 `size`、中身の受け取り先、中身の大きさ `needed`)。
///
/// # 契約
/// - 後: 大きさの受け取り先が無ければ `Kind`、中身の受け取り先が無ければ `Size`、入れ物が中身より小さければ `More`、他は `Contents` @kani(registry_query_delivery) @test(sake::guests registry::the_default_host_matches_windows)
pub(crate) const fn delivery(size: Va, Buffer { at, capacity }: Buffer, needed: u32) -> Delivery {
    if size.get() == 0 {
        Delivery::Kind
    } else if at.get() == 0 {
        Delivery::Size
    } else if capacity < needed {
        Delivery::More
    } else {
        Delivery::Contents
    }
}

/// 0 で終わっていなければ 0 を足した `units`。大きさ 0 の値はそのまま。
fn ended(units: &[u16]) -> Vec<u16> {
    let mut units = units.to_vec();
    if units.last().is_some_and(|&last| last != 0) {
        units.push(0);
    }
    units
}

/// 読む値。
pub(crate) struct Reading {
    /// 値の種類 (REG_*)。
    pub(crate) kind: u32,
    /// 答える中身 (文字列は 0 で終わる、A 版は ANSI、W 版は UTF-16)。
    pub(crate) bytes: Vec<u8>,
    /// 入れ物に入るなら `bytes` の前に同じ場所へ書くもの (A 版の文字列 の、0 で終わらせた UTF-16 のバイト)。
    pub(crate) under: Option<Vec<u8>>,
}

/// UTF-16 の単位のバイト。
pub(crate) fn le_bytes(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// 版の文字の単位。
pub(crate) const fn unit_of(chars: Encoding) -> Unit {
    match chars {
        Encoding::Ansi => Unit::Byte,
        Encoding::Wide => Unit::Word,
    }
}

/// UTF-16 の単位を ANSI のコードページのバイトにする。戻して同じ単位にならない文字 (置き換えや最も近い文字になるもの) は `None`。
///
/// # 契約
/// - 後: 測った変換はバイトから戻して同じ単位になる @test(a_converted_name_converts_back) @test(sake::guests regansi::the_default_host_matches_windows)
pub(crate) fn narrow(units: &[u16], code_page: CodePage) -> Option<Vec<u8>> {
    let bytes = codepage::ansi(units, code_page)?;
    (codepage::wide(&bytes, code_page)? == units).then_some(bytes)
}

/// 値の中身を Windows が持つ大きさ (文字列は 0 で終わらせた UTF-16 のバイト)。
pub(crate) fn wide_len(data: &Data) -> usize {
    match data {
        Data::Text(_, units) => ended(units).len().saturating_mul(2),
        Data::Bytes(_, bytes) => bytes.len(),
    }
}

/// A 版か W 版で読む値の種類と中身。
///
/// # 契約
/// - 拒む: A 版で [`narrow`] できない文字列の値
/// - 後: 種類と、版の中身 (文字列は 0 で終わらせた ANSI か UTF-16)、A 版の文字列 なら前に書く UTF-16 のバイト @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
pub(crate) fn read_as(chars: Encoding, code_page: CodePage, data: &Data) -> Result<Reading, Halt> {
    Ok(match (data, chars) {
        (Data::Text(kind, units), Encoding::Ansi) => {
            let units = ended(units);
            let bytes = narrow(&units, code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleString))?;
            Reading { kind: kind.code(), bytes, under: Some(le_bytes(&units)) }
        }
        (Data::Text(kind, units), Encoding::Wide) => Reading { kind: kind.code(), bytes: le_bytes(&ended(units)), under: None },
        (Data::Bytes(code, bytes), Encoding::Ansi | Encoding::Wide) => Reading { kind: *code, bytes: bytes.clone(), under: None },
    })
}

//! レジストリの関数の答えの決め方 (ゲストのメモリやキーの木に触らない部分)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Advapi32Case;
use crate::win::kernel32::folders::Chars;

use super::tree::Data;
use super::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, PREDEFINED_FIRST};

/// KEY_WOW64_64KEY
pub(super) const KEY_WOW64_64KEY: u32 = 0x100;
/// KEY_WOW64_32KEY
pub(super) const KEY_WOW64_32KEY: u32 = 0x200;

/// 開くキーの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    /// 渡したキーのまま (32 ビットのプロセスの既定の見え方)。
    Own,
    /// 64 ビットの見え方の HKEY_LOCAL_MACHINE。
    Machine64,
    /// 両方の印は選べない (ERROR_INVALID_PARAMETER)。
    Both,
}

/// `access` の選ぶ、キー `key` の見え方。
///
/// # 契約
/// - 拒む: HKEY_CURRENT_USER と HKEY_LOCAL_MACHINE の他のキーへの印なら `None` (Windows で測っていない)
/// - 後: 印が無いか KEY_WOW64_32KEY なら渡したキーのまま、KEY_WOW64_64KEY なら HKEY_LOCAL_MACHINE だけが 64 ビットの見え方、両方なら選べない @test(sake::guests cpukey::the_default_host_matches_windows) @kani(registry_open_answers) @test(sake::guests wincurver::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<View>)]
pub(super) const fn view_of(key: u32, access: u32) -> Option<View> {
    let wide = access & KEY_WOW64_64KEY != 0;
    let narrow = access & KEY_WOW64_32KEY != 0;
    match (wide, narrow) {
        (false, false) => Some(View::Own),
        _ if !matches!(key, HKEY_CURRENT_USER | HKEY_LOCAL_MACHINE) => None,
        (true, true) => Some(View::Both),
        (true, false) if key == HKEY_CURRENT_USER => Some(View::Own),
        (true, false) => Some(View::Machine64),
        (false, true) => Some(View::Own),
    }
}

/// RegOpenKeyA の空か NULL の名前で、`*result` に書くハンドル。
///
/// # 契約
/// - 拒む: 予め決まったキー (0x80000000 以上) でなければ `None` (開いたキーの空の名前は Windows で測っていない)
/// - 後: 予め決まったキーそのもの (guest/regopen.golden の open.null_name・open.empty_name・open.user_null) @kani(registry_open_answers)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn empty_name_handle(key: u32) -> Option<u32> {
    if key >= PREDEFINED_FIRST { Some(key) } else { None }
}

/// RegEnumValueA の番号の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Listing {
    /// 番号の値が無い (ERROR_NO_MORE_ITEMS)。
    End,
    /// 番号の値を書く。
    Value,
    /// 値はあるが、並びを測っていない。
    Unordered,
}

/// RegEnumValueA の番号 `index` の指すもの (値の数 `values`、並びを測ったキーか `ordered`)。
///
/// # 契約
/// - 後: 値が無いか、並びを測ったキーで番号が値の数以上なら `End` (guest/regopen.golden の d3d.values_end・guest/wincurver.golden の最後の enum)、並びを測ったキーの他の番号は `Value`、測っていないキーに値があれば `Unordered` @kani(registry_open_answers)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool) -> Listing)]
pub(super) const fn value_listing(values: u32, index: u32, ordered: bool) -> Listing {
    if values == 0 {
        Listing::End
    } else if !ordered {
        Listing::Unordered
    } else if index >= values {
        Listing::End
    } else {
        Listing::Value
    }
}

/// RegQueryValueExA が、ある値について種類の他に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    /// 何も書かない (大きさの受け取り先が無い)。
    Kind,
    /// 大きさだけを書いて成功する (中身の受け取り先が無い)。
    Size,
    /// 入れ物が足りないので、大きさだけを書いて ERROR_MORE_DATA。
    More,
    /// 中身と大きさを書く。
    Contents,
}

/// ある値の RegQueryValueExA が書くもの (大きさと中身の受け取り先の番地 `size`・`data`、入れ物の大きさ `capacity`、中身の大きさ `needed`)。
///
/// # 契約
/// - 後: 大きさの受け取り先が無ければ `Kind`、中身の受け取り先が無ければ `Size`、入れ物が中身より小さければ `More`、他は `Contents` @kani(registry_query_delivery) @test(sake::guests registry::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Delivery)]
pub(super) const fn delivery(size: u32, data: u32, capacity: u32, needed: u32) -> Delivery {
    if size == 0 {
        Delivery::Kind
    } else if data == 0 {
        Delivery::Size
    } else if capacity < needed {
        Delivery::More
    } else {
        Delivery::Contents
    }
}

/// REG_SZ の値を A 版で読むときの ANSI のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 拒む: ASCII でない文字があれば `End`
/// - 後: 各単位を 1 バイトにした列 (終わりが 0 でなければ 0 を足す)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Vec<u8>, End>)]
fn ansi_of(api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    let mut bytes = Vec::with_capacity(units.len().saturating_add(1));
    for unit in units {
        bytes.push(u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, Advapi32Case::NonAsciiStringValue))?);
    }
    if bytes.last() != Some(&0) {
        bytes.push(0);
    }
    Ok(bytes)
}

/// 読む値。
pub(super) struct Answer {
    /// 値の種類 (REG_*)。
    pub(super) kind: u32,
    /// 答える中身 (文字列は 0 で終わる、A 版は ANSI、W 版は UTF-16)。
    pub(super) bytes: Vec<u8>,
    /// 入れ物に入るなら `bytes` の前に同じ場所へ書くもの (A 版の文字列 の、0 で終わらせた UTF-16 のバイト)。
    pub(super) under: Option<Vec<u8>>,
}

/// REG_SZ の UTF-16 のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 後: 単位の並びのバイト (終わりが 0 でなければ 0 を足す) @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16]) -> Vec<u8>)]
fn terminated(units: &[u16]) -> Vec<u8> {
    let mut bytes: Vec<u8> = crate::guest::le_bytes(units);
    if units.last() != Some(&0) {
        bytes.extend([0, 0]);
    }
    bytes
}

/// A 版か W 版で読む値の種類と中身。
///
/// # 契約
/// - 拒む: A 版で ASCII でない文字列の値なら `End`
/// - 後: 種類と、版の中身 (文字列は 0 で終わらせた ANSI か UTF-16)、A 版の文字列 なら前に書く UTF-16 のバイト @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
pub(super) fn answer_of(api: &'static str, chars: Chars, data: &Data) -> Result<Answer, End> {
    Ok(match (data, chars) {
        (Data::Text(kind, units), Chars::Ansi) => Answer { kind: kind.code(), bytes: ansi_of(api, units)?, under: Some(terminated(units)) },
        (Data::Text(kind, units), Chars::Wide) => Answer { kind: kind.code(), bytes: terminated(units), under: None },
        (Data::Bytes(code, bytes), Chars::Ansi | Chars::Wide) => Answer { kind: *code, bytes: bytes.clone(), under: None },
    })
}

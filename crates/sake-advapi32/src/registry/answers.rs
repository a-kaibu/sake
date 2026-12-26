//! レジストリの関数の答えの決め方 (ゲストのメモリやキーの木に触らない部分)。

use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Advapi32Case;
use sake::win::kernel32::folders::Chars;

use super::tree::Data;
use super::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, PREDEFINED_FIRST};

/// KEY_WOW64_64KEY
pub(super) const KEY_WOW64_64KEY: u32 = 0x100;
/// KEY_WOW64_32KEY
pub(super) const KEY_WOW64_32KEY: u32 = 0x200;

/// 開くキーの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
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
///
/// 篩型で絞らない: 番号や語はどの値でも (比べるだけ)
pub(super) const fn view_of(key: u32, access: u32) -> Option<View> {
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
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
pub(super) const fn empty_name_handle(key: u32) -> Option<u32> {
    if key >= PREDEFINED_FIRST { Some(key) } else { None }
}

/// 名前の入れ物の大きさに対して書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    /// 名前と 0 が入る。
    Fits,
    /// A 版で 1 文字だけ足りない: 終わりを切った名前と 0 を書いて ERROR_MORE_DATA。
    Cut,
    /// 何も書かずに ERROR_MORE_DATA。
    Short,
}

/// `length` 文字の名前を `room` 文字の入れ物へ書くもの。
///
/// # 契約
/// - 後: 0 まで入れば `Fits`、A 版で名前の長さと同じ大きさなら `Cut`、他は `Short` (guest/regenum.golden) @kani(registry_open_answers)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
pub(super) const fn name_room(chars: Chars, room: u32, length: u32) -> Room {
    if room > length {
        Room::Fits
    } else if matches!(chars, Chars::Ansi) && room == length && length > 0 {
        Room::Cut
    } else {
        Room::Short
    }
}

/// 列挙する値の中身の受け取り先に対する答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slot {
    /// 名前か中身が入らない (ERROR_MORE_DATA)。
    More,
    /// 中身の受け取り先が無い: 大きさだけで成功する。
    Sizes,
    /// 中身を書く。
    Contents,
}

/// 名前が入ったか `named` と、中身の受け取り先 `data`・入れ物の大きさ `capacity`・中身の大きさ `needed` の答え。
///
/// # 契約
/// - 後: 名前が入らなければ `More`、中身の受け取り先が無ければ `Sizes`、入れ物が小さければ `More`、他は `Contents` @kani(registry_query_delivery)
///
/// 篩型で絞らない: 番地と大きさはどの値でも (比べるだけ)
pub(super) const fn value_slot(named: bool, data: u32, capacity: u32, needed: u32) -> Slot {
    if !named {
        Slot::More
    } else if data == 0 {
        Slot::Sizes
    } else if capacity < needed {
        Slot::More
    } else {
        Slot::Contents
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
fn terminated(units: &[u16]) -> Vec<u8> {
    let mut bytes: Vec<u8> = sake::guest::le_bytes(units);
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

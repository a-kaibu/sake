//! Windows が元から持つ HKEY_LOCAL_MACHINE\Software\Classes のキーの中身。CI の Windows 実機で下まで列挙したもの
//! (guest/classdefaults.golden) から、入れたアプリの持つキーと値を除いてある。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::key::KeyId;
use sake_num::{Absent, OrAbsent};

use crate::tree::{Data, Known, REG_EXPAND_SZ, REG_SZ, Registry, TextKind, units};

/// 一行に一つ: `K|キーの名前の並び` と、そのキーの `V|値の名前|種類|中身` (文字列はそのまま、他はバイトの十六進)。32 ビットの見え方。
const TABLE: &str = include_str!("defaults.txt");

/// 表を足す見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Width {
    /// 32 ビットの見え方。
    Narrow,
    /// 64 ビットの見え方。DLL の道が System32 になる (二つの見え方の列挙の違いはこれだけ)。
    Wide,
}

/// 表の一行。
#[derive(Debug, PartialEq, Eq)]
enum Line<'a> {
    /// キー。
    Key(&'a str),
    /// 直前のキーの値。
    Value(&'a str, Data),
}

/// 十六進の二桁ずつのバイト。
fn bytes(digits: &str) -> Option<Vec<u8>> {
    let (pairs, odd) = digits.as_bytes().as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    pairs.iter().map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()).collect()
}

/// 表の一行を読む。
fn line(text: &str, width: Width) -> Option<Line<'_>> {
    let (tag, rest) = text.split_once('|')?;
    if tag == "K" {
        return Some(Line::Key(rest));
    }
    let (name, rest) = rest.split_once('|')?;
    let (kind, content) = rest.split_once('|')?;
    let kind: u32 = kind.parse().ok()?;
    let data = match kind {
        REG_SZ | REG_EXPAND_SZ => {
            let content = match width {
                Width::Narrow => content.to_owned(),
                Width::Wide => content.replace(r"C:\Windows\SysWOW64\", r"C:\Windows\System32\"),
            };
            Data::Text(if kind == REG_SZ { TextKind::Plain } else { TextKind::Expand }, units(&content))
        }
        _ => Data::Bytes(kind, bytes(content)?),
    };
    Some(Line::Value(name, data))
}

/// `classes` の下に表のキーを足す。表のキーは中身を全て知っていて、途中だけのキーは並べた子のほかを知らない。
///
/// # 契約
/// - 後: 表のどの行も、キーか直前のキーの値になる @test(every_row_is_planted) @test(sake::guests classdefaults::the_default_host_matches_windows)
pub(super) fn add(registry: &mut Registry, classes: KeyId, width: Width) {
    let mut key = classes;
    for text in TABLE.lines() {
        match line(text, width) {
            Some(Line::Key(path)) => key = planted(registry, classes, path),
            Some(Line::Value(name, data)) => {
                if let Some(node) = registry.node_mut(key) {
                    node.values.store(units(name), data);
                }
            }
            None => {}
        }
    }
}

/// `classes` の下の名前の並び `path` の、中身を全て知っているキー。
fn planted(registry: &mut Registry, classes: KeyId, path: &str) -> KeyId {
    let (above, name) = path.rsplit_once('\\').map(|(above, name)| (Some(above), name)).absent(Absent::NotFound, (None, path));
    let mut parent = classes;
    if let Some(above) = above {
        let names: Vec<&str> = above.split('\\').collect();
        parent = registry.path(classes, &names);
    }
    match registry.child(parent, &units(name)) {
        Some(id) => id,
        None => registry.add(parent, &units(name), Known::All),
    }
}

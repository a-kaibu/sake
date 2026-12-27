//! API の実装状況を数える。分母は実機の DLL が公開する名前 (guest/exports*.golden)。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

/// guest/exports*.golden の DLL ごとの公開する名前を `into` に足す。DLL の名前は ".dll" を外した小文字。
///
/// 行の形は `<dll>.dll functions=.. names=..` の後に、空白で始まる名前の行。`<dll> missing` と `exports: start` は数えない。
pub fn exports(golden: &str, into: &mut BTreeMap<String, BTreeSet<String>>) {
    let mut current: Option<String> = None;
    for line in golden.lines() {
        if let Some(name) = line.strip_prefix(' ') {
            if let Some(names) = current.as_ref().and_then(|dll| into.get_mut(dll)) {
                names.insert(name.trim_end().to_owned());
            }
            continue;
        }
        let mut words = line.split_whitespace();
        let (Some(file), Some(second)) = (words.next(), words.next()) else { continue };
        if !second.starts_with("functions=") {
            current = None;
            continue;
        }
        let stem = file.strip_suffix(".dll").map_or(file, |stem| stem).to_ascii_lowercase();
        into.entry(stem.clone()).or_default();
        current = Some(stem);
    }
}

/// `.def` の EXPORTS の名前 (ゲストの中で動く DLL が持つ関数)。序数と別名の指定は名前に含めない。
#[must_use]
pub fn definitions(def: &str) -> BTreeSet<String> {
    def.lines()
        .skip_while(|line| line.trim() != "EXPORTS")
        .skip(1)
        .filter_map(|line| line.split(';').next().and_then(|code| code.split([' ', '=', '@']).find(|word| !word.is_empty())))
        .map(str::to_owned)
        .collect()
}

/// 一つの DLL の関数の数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Functions {
    /// DLL の名前。
    pub dll: String,
    /// sake が持つ関数のうち、実機の DLL も公開する名前の数。分母を測っていなければ sake が持つ数。
    pub implemented: usize,
    /// 実機の DLL が公開する名前の数。測っていなければ `None`。
    pub exported: Option<usize>,
    /// そのうち x64 のプログラムからも呼べる数。
    pub wide: usize,
}

/// sake が持つ関数の名前 (`ours`) と、そのうち x64 から呼べる名前を、実機が公開する名前と照らして数える。
#[must_use]
pub fn functions(dll: &str, ours: &BTreeSet<String>, wide: &BTreeSet<String>, exported: Option<&BTreeSet<String>>) -> Functions {
    let known = |name: &&String| match exported {
        Some(names) => names.contains(*name),
        None => true,
    };
    Functions {
        dll: dll.to_owned(),
        implemented: ours.iter().filter(known).count(),
        exported: exported.map(BTreeSet::len),
        wide: wide.iter().filter(|name| ours.contains(*name)).filter(known).count(),
    }
}

/// 一つの COM のインターフェイスの方法の数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Methods {
    /// DLL の名前。
    pub dll: String,
    /// インターフェイスの名前。
    pub interface: String,
    /// 中身のある方法の数。
    pub implemented: usize,
    /// 表にはあるが中身の無い方法 (呼ばれたら止まる) の名前。
    pub missing: Vec<String>,
}

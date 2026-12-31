//! フォルダーの中身から木の子を作る。

use crate::item::names::file_shown;

/// ディレクトリの中の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 名前 (UTF-16)。
    pub name: Vec<u16>,
    /// フォルダー。
    pub folder: bool,
    /// 隠し。
    pub hidden: bool,
    /// システム。
    pub system: bool,
    /// (フォルダーなら) 下に出るフォルダーがある。
    pub subfolders: bool,
}

/// 木の子の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    /// ディスクの名前。
    pub name: Vec<u16>,
    /// 木に出す名前。
    pub text: Vec<u16>,
    /// フォルダー。
    pub folder: bool,
    /// 開く印を付ける。
    pub expandable: bool,
}

/// 名前を出せない項目 (拡張子を隠すかを測っていない)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut(pub Vec<u16>);

/// ディレクトリの中身 `entries` の、木に出す子を並べる。`files` はファイルも出すか、`fold` は名前の照合の大文字の表。
///
/// # 契約
/// - 拒む: 表示名の決まりを測っていない拡張子のファイルは `LeftOut`
/// - 後: 隠しとシステムは出さず、フォルダーが先で、それぞれ大文字にした名前の順 @test(tests::folders_lead_and_names_rise)
pub fn children(entries: &[Entry], files: bool, fold: fn(u16) -> u16) -> Result<Vec<Child>, LeftOut> {
    let mut found = Vec::new();
    for entry in entries {
        if entry.hidden || entry.system || !(entry.folder || files) {
            continue;
        }
        let text = if entry.folder {
            entry.name.clone()
        } else {
            let Ok(shown) = file_shown(&entry.name) else {
                return Err(LeftOut(entry.name.clone()));
            };
            shown
        };
        let expandable = entry.folder && (files || entry.subfolders);
        found.push(Child { name: entry.name.clone(), text, folder: entry.folder, expandable });
    }
    found.sort_by_key(|child| (!child.folder, child.name.iter().map(|&unit| fold(unit)).collect::<Vec<u16>>()));
    Ok(found)
}

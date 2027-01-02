//! SHGetFileInfo の呼び出しの種類、型の名前、SHFILEINFOA の欄 (guest/seldir.golden、guest/shinfo.golden)。

use sake_winapi::word::Word;

pub mod calls;
pub mod exe;
pub mod names;
pub mod request;
pub mod sfgao;

/// 幅 `word` の SHFILEINFOA の hIcon の大きさ。後ろの欄はその分だけ後ろにある。
const fn icon_room(word: Word) -> u32 {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
}

/// SHFILEINFOA に書く値。
pub struct Filled<'a> {
    /// アイコンの番号。
    pub index: i32,
    /// 表示する名前の欄。
    pub name: &'a [u8],
    /// 種類の名前の欄。
    pub kind: &'a [u8],
}

impl Filled<'_> {
    /// 番地 `info` の構造体への書き込みを、書く順に返す: 先頭の欄 (hIcon 0、番号、属性 0)、表示する名前、種類の名前。
    ///
    /// # 契約
    /// - 後: 欄の番地と中身 @test(sake::guests seldir::the_default_host_matches_windows)
    #[must_use]
    pub fn writes(&self, info: u32, word: Word) -> [(u32, Vec<u8>); 3] {
        let icon = icon_room(word);
        let mut head = vec![0; sake_num::host_len(icon)];
        head.extend_from_slice(&self.index.to_le_bytes());
        head.extend_from_slice(&[0; 4]);
        let display = info.wrapping_add(icon).wrapping_add(8);
        [(info, head), (display, self.name.to_vec()), (display.wrapping_add(260), self.kind.to_vec())]
    }
}

/// 表示する名前と型の名前を書く呼び出しの欄。番号は書かない。
pub struct Texts<'a> {
    /// 表示する名前。
    pub display: &'a [u8],
    /// 型の名前。
    pub kind: &'a [u8],
    /// 属性の欄に書く値 (`None` は書かない)。
    pub attributes: Option<u32>,
}

impl Texts<'_> {
    /// 番地 `info` の構造体への書き込みを、書く順に返す: hIcon 0、属性、表示する名前、型の名前 (どちらも終わりの 0 を足す)。
    ///
    /// # 契約
    /// - 後: 欄の番地と中身 @test(prop_the_texts_go_to_their_fields)
    #[must_use]
    pub fn writes(&self, info: u32, word: Word) -> Vec<(u32, Vec<u8>)> {
        let icon = icon_room(word);
        let field = info.wrapping_add(icon).wrapping_add(4);
        let display = info.wrapping_add(icon).wrapping_add(8);
        let ended = |text: &[u8]| text.iter().copied().chain([0]).collect::<Vec<u8>>();
        let mut writes = vec![(info, vec![0; sake_num::host_len(icon)])];
        if let Some(attributes) = self.attributes {
            writes.push((field, attributes.to_le_bytes().to_vec()));
        }
        writes.extend([(display, ended(self.display)), (display.wrapping_add(260), ended(self.kind))]);
        writes
    }
}

#[cfg(test)]
mod tests;

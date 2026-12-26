//! GetModuleHandle の引く名前の決まり。
//!
//! 読み込んでいるモジュールは、実行ファイルと Windows のシステムの DLL である。名前はモジュールの名前か、拡張子かパスの
//! 付いたファイルの名前で、大文字と小文字を分けない (実機未確認: 16 ビットの Windows の実機が無い)。

#[cfg(test)]
mod tests;

use sake_save::Save;

/// 実行ファイルのモジュール。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Module {
    /// GetModuleHandle が返すハンドル (NE の頭を置いたセグメントのセレクター)。
    #[save(1)]
    pub handle: u16,
    /// NE の残る名前の表の頭にあるモジュールの名前。
    #[save(2)]
    pub name: Vec<u8>,
    /// 実行ファイルのパス。
    #[save(3)]
    pub path: Vec<u8>,
}

/// 名前の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// 実行ファイル。
    Own,
    /// Windows のシステムの DLL。
    System,
    /// 読み込んでいないモジュール。
    Absent,
}

/// `path` の最後の区切りより後。
fn file(path: &[u8]) -> &[u8] {
    let mut last = path;
    for part in path.split(|byte| matches!(byte, b'\\' | b'/' | b':')) {
        last = part;
    }
    last
}

impl Module {
    /// `query` の指すもの。
    ///
    /// # 契約
    /// - 後: 拡張子もパスも無ければモジュールの名前と、他はファイルの名前と比べる @test(a_name_finds_the_module_or_its_file)
    #[must_use]
    pub fn named(&self, query: &[u8]) -> Named {
        let asked = file(query);
        let own = if asked.len() == query.len() && !asked.contains(&b'.') {
            asked.eq_ignore_ascii_case(&self.name)
        } else {
            asked.eq_ignore_ascii_case(file(&self.path))
        };
        if own {
            return Named::Own;
        }
        let stem: Vec<u8> = asked.iter().copied().take_while(|byte| *byte != b'.').collect();
        if crate::api::is_module(&stem) { Named::System } else { Named::Absent }
    }
}

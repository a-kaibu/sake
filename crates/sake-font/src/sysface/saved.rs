//! 機械のフォントとゲストのフォントの保存。

use std::rc::Rc;

use sake_save::{Input, LoadError, Save, Writer};

use super::{FontFile, MachineFonts};

/// フォントの、保存に書くもの。
#[derive(Save)]
enum Source {
    /// 機械のフォントの名前。
    Machine(String),
    /// ゲストが渡したフォントの中身。
    Guest(Rc<[u8]>),
}

/// 面は書かず、中身から読み直す。
impl Save for FontFile {
    fn save(&self, out: &mut Writer) {
        let source = match &self.machine {
            Some(name) => Source::Machine(name.clone()),
            None => Source::Guest(Rc::clone(&self.bytes)),
        };
        source.save(out);
    }

    fn load(input: Input<'_>) -> Result<FontFile, LoadError> {
        match Source::load(input)? {
            Source::Machine(name) => {
                let MachineFonts(fonts) = input.tables()?;
                fonts.iter().find(|font| font.machine.as_ref() == Some(&name)).cloned().ok_or(LoadError::Unlinked)
            }
            Source::Guest(bytes) => FontFile::parse(&bytes).ok_or(LoadError::Malformed),
        }
    }
}

//! FO_RENAME: 名前を一つ、同じディレクトリの中で変える。

use sake_num::{Absent, OrAbsent as _};
use sake_winfiles::arranging::{self, Arranging, Source, find};
use sake_winfiles::relocating::Pair;

use super::change::{Spare, free_name, obstructed, settled};
use super::codes::{INVALID_NAME, MANY_SOURCES, MISSING, OTHER_DIRECTORY, SAME_FILE};
use super::run::{Run, Stop, parents, resolve};
use crate::fileop::{Question, wild};

impl Run {
    /// 名前を一つ変える。調べる順は、一つの元が無い、ワイルドカードの行き先、名前の数、ワイルドカードの元、
    /// 行き先が無い、行き先の道をファイルが塞ぐ、別のディレクトリ (guest/shfileop2.golden)。行き先が二つ以上なら一つ目を使う。
    pub(super) fn rename(&mut self, files: &mut dyn Arranging, from: &[Vec<u16>], to: Option<&[Vec<u16>]>) -> Result<u32, Stop> {
        let targets = to.absent_default(Absent::Omitted);
        let sources = match from {
            [source] if !wild(source) => match self.expand(files, source)? {
                Some(sources) => sources,
                None => return Ok(MISSING),
            },
            _ => Vec::new(),
        };
        if targets.iter().any(|name| wild(name)) {
            return Ok(INVALID_NAME);
        }
        let [name] = from else { return Ok(MANY_SOURCES) };
        if wild(name) {
            return Ok(MANY_SOURCES);
        }
        let Some(target) = targets.first() else { return Ok(OTHER_DIRECTORY) };
        let target = resolve(files, target)?;
        for Source { path, .. } in sources {
            let code = self.rename_one(files, Pair { from: path, to: target.clone() })?;
            if code != 0 {
                return Ok(code);
            }
        }
        Ok(0)
    }

    /// 在るもの `pair.from` の名前を `pair.to` に変える。
    fn rename_one(&mut self, files: &mut dyn Arranging, pair: Pair) -> Result<u32, Stop> {
        if pair.from.folded() == pair.to.folded() {
            return Ok(if self.flags.rename_on_collision() { 0 } else { SAME_FILE });
        }
        let blocked = obstructed(files, parents(&pair.to))?;
        if blocked != 0 {
            return Ok(blocked);
        }
        if pair.from.folded().parent() != pair.to.folded().parent() {
            return Ok(OTHER_DIRECTORY);
        }
        let mut made = pair.to.clone();
        if find(files, &pair.to)?.is_some() {
            if self.flags.rename_on_collision() {
                made = free_name(files, &pair.to, Spare::Numbered)?;
                self.renamed.push(Pair { from: pair.to, to: made.clone() });
            } else {
                self.ask(Question::Overwrite)?;
            }
        }
        settled(arranging::shift(files, &Pair { from: pair.from, to: made })?)?;
        Ok(0)
    }
}

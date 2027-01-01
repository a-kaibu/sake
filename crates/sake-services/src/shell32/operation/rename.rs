//! FO_RENAME: 名前を一つ、同じディレクトリの中で変える。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_kernel32::shellfile;
use sake_shell32_core::fileop::{self, Question};

use super::change::blocked;
use super::run::{Run, Stop, parents};
use super::{INVALID_NAME, MANY_SOURCES, MISSING, OTHER_DIRECTORY, SAME_FILE};
use crate::shell32::Shell32;

impl Run {
    /// 名前を一つ変える。調べる順は、一つの元が無い、ワイルドカードの行き先、名前の数、ワイルドカードの元、
    /// 行き先が無い、行き先の道をファイルが塞ぐ、別のディレクトリ (guest/shfileop2.golden)。行き先が二つ以上なら一つ目を使う。
    pub(super) fn rename(&mut self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>], to: Option<&[Vec<u16>]>) -> Result<u32, Stop> {
        let targets = to.absent_default(Absent::Omitted);
        let sources = match from {
            [source] if !fileop::wild(source) => match self.expand(ctx, source)? {
                Some(sources) => sources,
                None => return Ok(MISSING),
            },
            _ => Vec::new(),
        };
        if targets.iter().any(|name| fileop::wild(name)) {
            return Ok(INVALID_NAME);
        }
        let [name] = from else { return Ok(MANY_SOURCES) };
        if fileop::wild(name) {
            return Ok(MANY_SOURCES);
        }
        let Some(target) = targets.first() else { return Ok(OTHER_DIRECTORY) };
        let api = self.api;
        let target = shellfile::resolve(&mut ctx.base(), api, target)?;
        for source in sources {
            if source.path.folded() == target.folded() {
                return Ok(if self.flags.rename_on_collision() { 0 } else { SAME_FILE });
            }
            let blocked = blocked(ctx, parents(&target))?;
            if blocked != 0 {
                return Ok(blocked);
            }
            if parents(&source.path.folded().into_path()) != parents(&target.folded().into_path()) {
                return Ok(OTHER_DIRECTORY);
            }
            let mut made = target.clone();
            if shellfile::look(&mut ctx.base(), &made)?.is_some() {
                if self.flags.rename_on_collision() {
                    made = self.free_name(ctx, made, fileop::numbered_name)?;
                    self.renamed.push((target.clone(), made.clone()));
                } else {
                    self.ask(Question::Overwrite)?;
                }
            }
            let moved = shellfile::move_entry(&mut ctx.base(), api, &source.path, &made)?;
            self.check(moved)?;
        }
        Ok(0)
    }
}

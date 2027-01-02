//! 一回の `SHFileOperation` の実行: 元の名前の展開と、機能ごとの振り分け。

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;
use sake_winapi::step::Halt;
use sake_winfiles::arranging::{self, Arranging, Source, find, matching};
use sake_winfiles::relocating::Pair;
use sake_winfiles::volume::Kind;

use super::change::remove;
use super::codes::MISSING;
use super::transfer::Placing;
use crate::cases::Shell32Case;
use crate::fileop::{Flags, Function, Question, wild};
use crate::shell::refused;

/// 名前の最後の部分を除いた部分。
pub(super) fn parents(path: &HostPath) -> &[Wtf8] {
    path.parts().split_last().map(|(_, parents)| parents).absent_default(Absent::Empty)
}

/// 名前 `units` の道筋 (相対の名前は今のディレクトリから)。
///
/// # Errors
/// 扱わない形の名前、名前の誤り、根。
pub(super) fn resolve(files: &dyn Arranging, units: &[u16]) -> Result<HostPath, Halt> {
    let path = arranging::resolve(units, files.current_dir())?;
    if path.parts().is_empty() { Err(Halt::Refused(Kernel32Case::PathWithoutName.into())) } else { Ok(path) }
}

/// 操作を途中で止めるもの。
#[derive(Debug)]
pub(super) enum Stop {
    /// 呼び出しを終わらせる。
    Halt(Halt),
    /// 断られた変更。戻り値はこの番号で、残りは変えない。
    Refused(u32),
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Stop::Halt(halt)
    }
}

/// 一回の呼び出し。
#[derive(Debug)]
pub(super) struct Run {
    /// 旗。
    pub(super) flags: Flags,
    /// 在る名前を避けた、使うはずだった道筋 (`from`) と作った道筋 (`to`)。
    pub(super) renamed: Vec<Pair>,
}

impl Run {
    /// まだ何も避けていない呼び出し。
    pub(super) const fn new(flags: Flags) -> Run {
        Run { flags, renamed: Vec::new() }
    }

    /// 窓で尋ねるか知らせる場面 `question` に、旗で答えが決まっていなければ止まる。
    pub(super) fn ask(&self, question: Question) -> Result<(), Halt> {
        if self.flags.silent_about(question) { Ok(()) } else { Err(refused(Shell32Case::FileOperationDialog)) }
    }

    /// 元の名前 `name` が指すもの (ワイルドカードは当たるもの全て、無ければ空。他は一つで、無ければ `None`)。
    pub(super) fn expand(&self, files: &mut dyn Arranging, name: &[u16]) -> Result<Option<Vec<Source>>, Halt> {
        if wild(name) {
            let mut sources = matching(files, name)?;
            if self.flags.files_only() {
                sources.retain(|source| source.kind == Kind::File);
            }
            return Ok(Some(sources));
        }
        let path = resolve(files, name)?;
        Ok(find(files, &path)?.map(|kind| vec![Source { path, kind }]))
    }

    /// 元の名前の並び全てが指すもの。一つでも無いか、当たらない名前があれば `None` (何も変える前に確かめる)。
    pub(super) fn expand_all(&self, files: &mut dyn Arranging, from: &[Vec<u16>]) -> Result<Option<Vec<Vec<Source>>>, Halt> {
        let mut all = Vec::with_capacity(from.len());
        for name in from {
            let Some(sources) = self.expand(files, name)? else { return Ok(None) };
            all.push(sources);
        }
        Ok(Some(all))
    }

    /// 元の並びを消す。
    fn delete(&self, files: &mut dyn Arranging, from: &[Vec<u16>]) -> Result<u32, Stop> {
        let Some(all) = self.expand_all(files, from)? else { return Ok(MISSING) };
        let sources = all.concat();
        if !sources.is_empty() {
            self.ask(Question::Delete)?;
        }
        for source in &sources {
            remove(files, source)?;
        }
        Ok(0)
    }

    /// 機能 `function` を元の並び `from` と行き先の並び `to` (NULL なら `None`) にする。戻り値の番号を返す。
    pub(super) fn run(&mut self, files: &mut dyn Arranging, function: Function, from: &[Vec<u16>], to: Option<&[Vec<u16>]>) -> Result<u32, Stop> {
        match function {
            Function::Delete => self.delete(files, from),
            Function::Rename => self.rename(files, from, to),
            Function::Copy => self.transfer(files, Placing::Copy, from, to),
            Function::Move => self.transfer(files, Placing::Move, from, to),
        }
    }
}

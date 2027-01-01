//! 一回の SHFileOperation の実行: 元の名前の展開と、機能ごとの振り分け。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::host::HostPath;
use sake::text::Wtf8;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::look::Kind;
use sake_kernel32::shellfile::{self, Held, Refused};
use sake::win::error::WinError;
use sake_shell32_core::fileop::{self, Flags, Function, Question};

use super::{HELD_REPLACED, HELD_TARGET, MISSING};
use crate::shell32::cases::Shell32Case;
use crate::shell32::Shell32;

/// 操作を止めるもの。
pub(super) enum Stop {
    /// 呼び出しを終わらせる。
    End(End),
    /// 断られた操作。戻り値はこの番号で、残りは変えない。
    Refused(u32),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// 元の一つ。
pub(super) struct Source {
    /// 道筋。
    pub(super) path: HostPath,
    /// 種類。
    pub(super) kind: Kind,
}

/// 名前の最後の部分を除いた部分。
pub(super) fn parents(path: &HostPath) -> &[Wtf8] {
    path.parts().split_last().map(|(_, parents)| parents).absent_default(Absent::Empty)
}

/// 名前の最後の部分。
pub(super) fn leaf(path: &HostPath) -> Wtf8 {
    path.parts().last().cloned().absent_with(Absent::Empty, || Wtf8::from(""))
}

/// 一回の呼び出し。
pub(super) struct Run {
    /// 呼ばれた関数の名前。
    pub(super) api: &'static str,
    /// 旗。
    pub(super) flags: Flags,
    /// 在る名前を避けた、使うはずだった道筋と作った道筋の組。
    pub(super) renamed: Vec<(HostPath, HostPath)>,
}

impl Run {
    /// まだ何も避けていない呼び出し。
    pub(super) const fn new(api: &'static str, flags: Flags) -> Run {
        Run { api, flags, renamed: Vec::new() }
    }

    /// 操作の結果 `done` が断られていれば [`Stop`]。開いているファイルの衝突は、写しの先なら 0x7C、他は 0x20
    /// 置き換える先を塞がれた移動は 0x78 (guest/shlocked.golden)。他の断りは測っていないので `End`。
    pub(super) fn check(&self, done: Result<(), Refused>) -> Result<(), Stop> {
        let Err(refused) = done else { return Ok(()) };
        Err(match refused.held {
            Some(Held::Target) => Stop::Refused(HELD_TARGET),
            Some(Held::Replaced) => Stop::Refused(HELD_REPLACED),
            Some(Held::Source) => Stop::Refused(WinError::SHARING_VIOLATION.number()),
            None => Stop::End(unsupported(self.api, Shell32Case::FileOperationRefused)),
        })
    }

    /// 窓で尋ねるか知らせる場面 `question` に、旗で答えが決まっていなければ `End`。
    pub(super) fn ask(&self, question: Question) -> Result<(), End> {
        if self.flags.silent_about(question) { Ok(()) } else { Err(unsupported(self.api, Shell32Case::FileOperationDialog)) }
    }

    /// 元の名前 `name` が指すもの (ワイルドカードは当たるもの全て、無ければ空。他は一つで、無ければ `None`)。
    pub(super) fn expand(&self, ctx: &mut Ctx<'_, '_, Shell32>, name: &[u16]) -> Result<Option<Vec<Source>>, End> {
        let api = self.api;
        if fileop::wild(name) {
            let matched = shellfile::matching(&mut ctx.base(), api, name)?;
            let files_only = self.flags.files_only();
            let mut sources = Vec::new();
            for (path, kind) in matched {
                if !files_only || kind == Kind::File {
                    sources.push(Source { path, kind });
                }
            }
            return Ok(Some(sources));
        }
        let path = shellfile::resolve(&mut ctx.base(), api, name)?;
        let kind = shellfile::look(&mut ctx.base(), &path)?;
        Ok(kind.map(|kind| vec![Source { path, kind }]))
    }

    /// 元の名前の並び全てが指すもの。一つでも無いか、当たらない名前があれば `None` (何も変える前に確かめる)。
    pub(super) fn expand_all(&self, ctx: &mut Ctx<'_, '_, Shell32>, from: &[Vec<u16>]) -> Result<Option<Vec<Vec<Source>>>, End> {
        let mut all = Vec::with_capacity(from.len());
        for name in from {
            let Some(sources) = self.expand(ctx, name)? else { return Ok(None) };
            all.push(sources);
        }
        Ok(Some(all))
    }

    /// 機能 `function` を元の並び `from` と行き先の並び `to` (NULL なら `None`) にする。戻り値の番号を返す。
    pub(super) fn run(&mut self, ctx: &mut Ctx<'_, '_, Shell32>, function: Function, from: &[Vec<u16>], to: Option<Vec<Vec<u16>>>) -> Result<u32, Stop> {
        match function {
            Function::Delete => {
                let Some(all) = self.expand_all(ctx, from)? else { return Ok(MISSING) };
                if all.iter().any(|sources| !sources.is_empty()) {
                    self.ask(Question::Delete)?;
                }
                for source in all.iter().flatten() {
                    self.remove(ctx, &source.path, source.kind)?;
                }
                Ok(0)
            }
            Function::Rename => self.rename(ctx, from, to.as_deref()),
            Function::Copy | Function::Move => self.transfer(ctx, function, from, to),
        }
    }
}

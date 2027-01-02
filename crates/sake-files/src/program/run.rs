//! 実行ファイルを読んで動かす。

use crate::{Answer, Failure, Files, Refusal};
use crate::open::{LastLink, stored};
use crate::path::Path;
use crate::store::Store;
use crate::tree::{Body, End, Last, NodeId, SEARCH};

use super::Program;

impl<S: Store> Files<S> {
    /// 名前の指す、実行できるファイル。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由、普通のファイルでないか実行する権限が無ければ `Refusal::Denied`、`link` が断るリンクなら `Refusal::TooManyLinks`、書けるように開いたものがあれば `Refusal::Running`
    /// - 後: ファイルと、それを引いた名前 @test(running_programs_match_linux)
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(a_failed_program_leaves_the_tables_whole)
    pub fn executable(&mut self, path: Path<'_>, link: LastLink) -> Answer<Program> {
        let found = self.find(path, match link {
            LastLink::Follow => End::Follow,
            LastLink::Refuse | LastLink::Open => End::Keep,
        })?;
        let spot = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        let node = spot.node;
        match self.tree.node(node)?.body {
            Body::File => {}
            Body::Directory(_) | Body::Device(_) | Body::Fifo | Body::Socket | Body::Told(..) | Body::Namespace(_) => return Err(Refusal::Denied.into()),
            Body::Link(_) | Body::Magic(_) => return Err(Refusal::TooManyLinks.into()),
        }
        if self.tree.mounts.flags(spot.mount).noexec {
            return Err(Refusal::Denied.into());
        }
        self.tree.permit(node, self.own, SEARCH)?;
        if self.table.writes(node) {
            return Err(Refusal::Running.into());
        }
        match found.last {
            Last::Named(name) => Ok(Program { node: spot, parent: found.parent, name, gone: false }),
            Last::Program(program) | Last::Opened(program) => Ok(program),
            Last::Here | Last::Up | Last::Root | Last::Long(_) | Last::Unusable => Err(Failure::Broken("名前の無い所にファイルがある")),
        }
    }

    /// 今のプロセスの動かしているプログラム。
    ///
    /// # 契約
    /// - 拒む: まだ始めていなければ `None`
    /// - 後: 最後に [`Files::run`] したもの @test(a_failed_program_leaves_the_tables_whole)
    #[must_use]
    pub fn program(&self) -> Option<Program> {
        self.tree.program(self.tree.process()).ok().cloned()
    }

    /// 実行するファイルの内容の全て。
    ///
    /// # 契約
    /// - 拒む: 置き場所の失敗なら `Refusal`、大きすぎれば `Refusal::Overflow`
    /// - 後: 始めから終わりまでの内容。読んだ時刻を残す @test(running_programs_match_linux)
    /// - 失敗: 変えうる self.store — 読む途中で失敗する @test(a_failed_program_leaves_the_tables_whole)
    #[flux_rs::spec(fn(&mut Self, &Program) -> Result<Vec<u8>, Failure>)]
    pub fn code(&mut self, program: &Program) -> Answer<Vec<u8>> {
        let content = program.node.node.content();
        let size = self.store.size(content).map_err(stored)?;
        let mut code = vec![0; usize::try_from(size).map_err(|_| Refusal::Overflow)?];
        let read = self.store.read(content, 0, &mut code).map_err(stored)?;
        code.truncate(read);
        self.tree.accessed(program.node.node, self.rules.reading)?;
        Ok(code)
    }

    /// 今のプロセスのプログラムを `program` に替え、替えるときに閉じる印のある記述子を閉じる。
    ///
    /// # 契約
    /// - 前: `program` は、このファイルの木から引いてから変わっていない @caller
    /// - 拒む: 前のプログラムか閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: 動いているプログラムは `program` で、印のある記述子は開いていない @test(running_programs_match_linux)
    /// - 失敗: 変えうる self — 内容を捨てる前まで変えた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn run(&mut self, program: Program) -> Answer<()> {
        let freed = self.tree.run(self.tree.process(), Some(program))?;
        self.discard(freed)?;
        for fd in self.table.closing() {
            self.close(fd)?;
        }
        self.sweep()
    }

    /// 書いてよいように、動いているプログラムでないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 動いているプログラムのファイルなら `Refusal::Running`
    /// - 後: 他のもの @test(running_programs_match_linux)
    pub(crate) fn idle(&self, id: NodeId) -> Answer<()> {
        if self.tree.runs(id) { Err(Refusal::Running.into()) } else { Ok(()) }
    }
}

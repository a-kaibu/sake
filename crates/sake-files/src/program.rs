//! プログラムの実行のためのファイル: 実行できるものを引く、動いているプログラム、プロセスを見せる `/proc`。

use crate::name::Name;
use crate::open::{LastLink, stored};
use crate::path::Path;
use crate::store::Store;
use crate::tree::{Body, End, Last, NewBody, NodeId, OPEN_DIRECTORY, RIGHTS, SEARCH};
use crate::{Answer, Failure, Files, Identity, Refusal};

/// `/proc` のディレクトリの権限。
const PROCESS_DIRECTORY: u16 = 0o555;

/// 実行するファイルと、それを引いた名前。名前を付け替えれば追い、外せば最後の名前を覚えている。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub(crate) node: NodeId,
    /// 名前のあるディレクトリ。
    pub(crate) parent: NodeId,
    pub(crate) name: Name,
    /// 名前が外れたか。
    pub(crate) gone: bool,
}

impl Program {
    /// `parent` の中の `name` で引いたものか。
    ///
    /// # 契約
    /// - 後: その名前がまだあり、それで引いたものなら真
    pub(crate) fn is(&self, parent: NodeId, name: &Name) -> bool {
        !self.gone && self.parent == parent && self.name == *name
    }

    /// 動いている間、木の中の使っているもの。
    ///
    /// # 契約
    /// - 後: ファイルと、名前のあるディレクトリ
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&Self) -> [NodeId; 2])]
    pub(crate) const fn uses(&self) -> [NodeId; 2] {
        [self.node, self.parent]
    }
}

impl<S: Store> Files<S> {
    /// 根からの名前 `path` に、`owner` の持つディレクトリを置き、そこに居る。途中に無いディレクトリは `above` が持つ。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、もう在れば `Refusal`
    /// - 後: 今のディレクトリは、新しい空のディレクトリ @test(sake-linux disk::tests::a_program_starts_in_an_empty_directory)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中のディレクトリを作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 権限はどの値でも
    #[flux_rs::spec(fn(&mut Self, &[u8], Identity, Identity, u16) -> Result<(), Failure>)]
    pub fn settle(&mut self, path: &[u8], above: Identity, owner: Identity, mode: u16) -> Answer<()> {
        let home = self.tree.plant(&self.rules, path, NewBody::Directory, above, owner, mode)?.node;
        self.tree.hold(home);
        let before = std::mem::replace(&mut self.current, home);
        let freed = self.tree.release(before)?;
        self.discard(freed)
    }

    /// 根からの名前 `path` に、内容 `contents` の、`owner` の持つ誰でも実行できるファイルを置き、それを動いているプログラムにする。
    ///
    /// # 契約
    /// - 拒む: 途中がディレクトリでないか、もう在るか、置き場所が足りなければ `Refusal`
    /// - 後: 動いているプログラムは `path` のファイル @test(running_programs_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 名前を作った後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8], Identity, &[u8]) -> Result<(), Failure>)]
    pub fn install(&mut self, path: &[u8], owner: Identity, contents: &[u8]) -> Answer<()> {
        let program = self.tree.plant(&self.rules, path, NewBody::File, owner, owner, OPEN_DIRECTORY)?;
        let content = program.node.get();
        self.store.create(content).map_err(stored)?;
        self.store.write(content, 0, contents).map_err(stored)?;
        self.run(program)
    }

    /// 番号 `process` のこのプロセスだけを見せる `/proc` を置く。知らない名前は無いと答えずに止める。
    ///
    /// # 契約
    /// - 拒む: もう在れば `Refusal`
    /// - 後: `/proc/self` は `/proc/<番号>` を、`/proc/<番号>/exe` は動いているプログラムを指す @test(running_programs_match_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — 前の名前を置いた後で断る @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32, Identity) -> Result<(), Failure>)]
    pub fn show_process(&mut self, process: u32, system: Identity) -> Answer<()> {
        let number = process.to_string();
        let inner = format!("/proc/{number}");
        let own = self.identity;
        let nodes = [
            ("/proc", NewBody::Directory, system, PROCESS_DIRECTORY),
            (&inner, NewBody::Directory, own, PROCESS_DIRECTORY),
            (&format!("{inner}/exe"), NewBody::Program, own, RIGHTS),
            ("/proc/self", NewBody::Link(number.as_bytes().into()), system, RIGHTS),
        ];
        for (path, body, owner, mode) in nodes {
            let planted = self.tree.plant(&self.rules, path.as_bytes(), body, system, owner, mode)?;
            self.tree.belong_to_system(planted.node)?;
        }
        Ok(())
    }

    /// 名前の指す、実行できるファイル。
    ///
    /// # 契約
    /// - 拒む: 無いか、たどれなければその理由、普通のファイルでないか実行する権限が無ければ `Refusal::Denied`、`link` が断るリンクなら `Refusal::TooManyLinks`、書けるように開いたものがあれば `Refusal::Running`
    /// - 後: ファイルと、それを引いた名前 @test(running_programs_match_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(a_failed_program_leaves_the_tables_whole)
    pub fn executable(&mut self, path: Path<'_>, link: LastLink) -> Answer<Program> {
        let found = self.find(path, match link {
            LastLink::Follow => End::Follow,
            LastLink::Refuse | LastLink::Open => End::Keep,
        })?;
        let node = found.node.ok_or(Failure::Refused(Refusal::NoEntry))?;
        match self.tree.node(node)?.body {
            Body::File => {}
            Body::Directory(_) => return Err(Refusal::Denied.into()),
            Body::Link(_) | Body::Program => return Err(Refusal::TooManyLinks.into()),
        }
        self.tree.permit(node, self.identity, SEARCH)?;
        if self.table.writes(node) {
            return Err(Refusal::Running.into());
        }
        match (found.last, self.tree.program()) {
            (Last::Named(name), _) => Ok(Program { node, parent: found.parent, name, gone: false }),
            (Last::Program, Some(program)) => Ok(program.clone()),
            (Last::Here | Last::Up | Last::Root | Last::Long(_) | Last::Program, _) => Err(Failure::Broken("名前の無い所にファイルがある")),
        }
    }

    /// 動いているプログラム。
    ///
    /// # 契約
    /// - 拒む: まだ始めていなければ `None`
    /// - 後: 最後に [`Files::run`] したもの @test(a_failed_program_leaves_the_tables_whole)
    #[must_use]
    pub fn program(&self) -> Option<Program> {
        self.tree.program().cloned()
    }

    /// 実行するファイルの内容の全て。
    ///
    /// # 契約
    /// - 拒む: 置き場所の失敗なら `Refusal`、大きすぎれば `Refusal::Overflow`
    /// - 後: 始めから終わりまでの内容。読んだ時刻を残す @test(running_programs_match_linux)
    /// - 変える: self.store, self.tree
    /// - 失敗: 変えうる self.store — 読む途中で失敗する @test(a_failed_program_leaves_the_tables_whole)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&mut Self, &Program) -> Result<Vec<u8>, Failure>)]
    pub fn code(&mut self, program: &Program) -> Answer<Vec<u8>> {
        let content = program.node.get();
        let size = self.store.size(content).map_err(stored)?;
        let mut code = vec![0; usize::try_from(size).map_err(|_| Refusal::Overflow)?];
        let read = self.store.read(content, 0, &mut code).map_err(stored)?;
        code.truncate(read);
        self.tree.accessed(program.node, self.rules.reading)?;
        Ok(code)
    }

    /// 動いているプログラムを `program` に替え、替えるときに閉じる印のある記述子を閉じる。
    ///
    /// # 契約
    /// - 前: `program` は、このファイルの木から引いてから変わっていない @caller
    /// - 拒む: 前のプログラムか閉じたファイルの内容を捨てられなければ `Refusal::Io`
    /// - 後: 動いているプログラムは `program` で、印のある記述子は開いていない @test(running_programs_match_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 内容を捨てる前まで変えた後で断る @test(a_failed_program_leaves_the_tables_whole)
    pub fn run(&mut self, program: Program) -> Answer<()> {
        let freed = self.tree.run(program)?;
        self.discard(freed)?;
        for fd in self.table.closing() {
            self.close(fd)?;
        }
        Ok(())
    }

    /// 書いてよいように、動いているプログラムでないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 動いているプログラムのファイルなら `Refusal::Running`
    /// - 後: 他のもの @test(running_programs_match_linux)
    pub(crate) fn idle(&self, id: NodeId) -> Answer<()> {
        if self.tree.program().is_some_and(|program| program.node == id) { Err(Refusal::Running.into()) } else { Ok(()) }
    }
}

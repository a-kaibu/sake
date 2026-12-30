//! #include と #line。

use super::*;

impl State {
    /// `#include`。
    ///
    /// # 契約
    /// - 拒む: 中身がまだ無ければ [`Stop::Open`]、開けなければ [`Stop::Failed`]、空のソースを取り込めない関数の、マクロの引数の外の空のソースなら [`Stop::Invalid`]
    /// - 後: 行の終わりを渡してから、取り込んだソースを読む @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 名前を読んだ後に止まる
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn include(&mut self) -> Result<(), Stop> {
        let Some((path, system)) = self.path(true) else {
            let token = self.plain();
            self.unexpected(&token);
            if token.kind == Kind::End {
                self.queue.push_back(token);
                return Ok(());
            }
            let next = self.plain();
            if token.ends() || !next.ends() {
                self.refuse(next);
            } else {
                self.queue.push_back(next);
            }
            return Ok(());
        };
        let mut end = self.plain();
        let name = self.sources.bytes(path.text).to_vec();
        if !self.handler {
            let text = b"No include handler specified, can't perform a #include. Use D3DX APIs or provide your own include handler.";
            self.report(path.place, "error X1505", &[text]);
            return Err(Stop::Failed);
        }
        if self.included.len() >= NESTED_FILES {
            self.report(path.place, "error X1506", &[b"too many nested #includes"]);
            return Err(Stop::Failed);
        }
        let Some(given) = self.given.get(self.opened).cloned() else {
            return Err(Stop::Open(Request { name, system, parent: self.file().opened }));
        };
        let Some(text) = given else {
            self.report(path.place, "error X1507", &[b"failed to open source file: '", &name, b"'"]);
            return Err(Stop::Failed);
        };
        let source = self.sources.add(text);
        if self.sources.size(source) == 0 && self.calling.is_empty() && !self.hollow {
            self.closed.push(self.opened);
            return Err(Stop::Invalid);
        }
        if !end.ends() {
            self.unexpected(&end);
            self.drop_line();
            end = self.plain();
        }
        self.queue.push_back(end.newline());
        let name = self.sources.enrolled(&name);
        self.included.push(File { lexer: Lexer::new(source, name, Blame::Start), base: self.groups.len(), opened: Some(self.opened) });
        self.opened = self.opened.saturating_add(1);
        Ok(())
    }

    /// `#line`。
    ///
    /// # 契約
    /// - 後: 次の行の番号と、あれば名前を変える @test(sake::guests d3dpremix::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) fn renumber(&mut self) {
        let number = self.plain();
        let value = if number.kind == Kind::Integer { u32::try_from(scan::value(self.sources.bytes(number.text)).value).ok() } else { None };
        let Some(value) = value else { return self.refuse(number) };
        if let Some((path, _)) = self.path(false) {
            let name = self.sources.bytes(path.text).to_vec();
            let name = self.sources.renamed(name);
            let lexer = self.lexer();
            lexer.renumber(value.wrapping_sub(1).wrapping_add(lexer.line.wrapping_sub(path.place.last_line)), Some(name));
            let end = self.plain();
            return self.settle(end);
        }
        let end = self.plain();
        let lexer = self.lexer();
        let passed = lexer.line.wrapping_sub(end.place.last_line);
        if end.ends() {
            lexer.line = value.wrapping_add(passed).wrapping_sub(if end.kind == Kind::End { 2 } else { 1 });
            return self.settle(end);
        }
        self.unexpected(&end);
        self.lexer().renumber(value.wrapping_add(passed).wrapping_sub(2), None);
        self.abandon();
    }
}

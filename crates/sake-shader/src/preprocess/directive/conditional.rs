//! 条件の指令 (#if・#elif・#else・#endif) と、読み飛ばし。

use super::*;

impl State {
    /// 条件の値 `value` の組を始める。
    ///
    /// # 契約
    /// - 後: 値が無ければ (式の誤り) 組を作らない。偽なら読み飛ばし始める @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Option<bool>))]
    pub(super) fn group(&mut self, value: Option<bool>) {
        if let Some(taken) = value {
            self.groups.push(Group { taken, last: false });
            if !taken {
                self.start_skip();
            }
        }
    }

    /// 偽の枝を読み飛ばし始める。
    ///
    /// # 契約
    /// - 後: 指令の行の終わりは渡さない @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    fn start_skip(&mut self) {
        self.skip = Some(0);
        self.queue.clear();
    }

    /// `#ifdef` と `#ifndef`。マクロがあるときに真かを `wanted` で渡す。
    ///
    /// # 契約
    /// - 拒む: マクロが多すぎれば [`Stop::Refused`]
    /// - 後: 名前でなければ組を作らない。後ろの余計な字句は誤りにするが、値は使う @test(sake::guests d3dpreif::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 名前までを読む
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<(), Stop>)]
    pub(super) fn known(&mut self, wanted: bool) -> Result<(), Stop> {
        let Some(name) = self.named() else { return Ok(()) };
        let known = self.defined(name.text)?;
        let end = self.plain();
        self.settle(end);
        self.group(Some(known == wanted));
        Ok(())
    }

    /// 真の枝を読んでいるときの `#elif`。
    ///
    /// # 契約
    /// - 拒む: 式が続けられなければ [`Stop`]
    /// - 後: 式を調べてから組を見る。式の誤りなら読み続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn elif(&mut self) -> Result<(), Stop> {
        let answer = condition::evaluate(self)?;
        let Some(next) = answer.next else { return Ok(()) };
        let mut skip = false;
        if answer.value.is_some() {
            let base = self.file().base;
            match self.groups.last().copied() {
                Some(group) if self.groups.len() > base => {
                    skip = !group.last;
                    if group.last {
                        self.report(next.place, "error X1513", &[b"unexpected #elif following #else"]);
                    }
                }
                _ => self.report(next.place, "error X1508", &[b"unexpected #elif"]),
            }
        }
        self.settle(next);
        if skip {
            self.start_skip();
        }
        Ok(())
    }

    /// 真の枝を読んでいるときの、位置 `word` の `#else`。
    ///
    /// # 契約
    /// - 後: 組が無いか 2 つ目なら誤りにして読み続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Place))]
    pub(super) fn otherwise(&mut self, word: Place) {
        let base = self.file().base;
        let open = self.groups.len() > base;
        let skip = match self.groups.last_mut() {
            Some(group) if open => !core::mem::replace(&mut group.last, true),
            _ => false,
        };
        if !open {
            self.report(word, "error X1509", &[b"unexpected #else"]);
        } else if !skip {
            self.report(word, "error X1514", &[b"unexpected #else following #else"]);
        }
        let end = self.plain();
        self.settle(end);
        if skip {
            self.start_skip();
        }
    }

    /// 偽の枝を、真の枝が始まるか終わりに着くまで読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: `#elif` の式が続けられなければ [`Stop`]
    /// - 後: 行ごとに字句に切り、`#` で始まる行だけを見る @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    pub(super) fn skipped(&mut self) -> Result<(), Stop> {
        let mut start = true;
        while let Some(depth) = self.skip {
            self.spend()?;
            let token = self.plain();
            if token.kind == Kind::End {
                self.unclosed(&token);
                self.queue.push_back(token);
                return Ok(());
            }
            let hash = core::mem::replace(&mut start, token.ends()) && self.sources.is(&token, b"#");
            if !hash {
                continue;
            }
            self.hash = token.place;
            let word = self.plain();
            if word.ends() {
                start = true;
                if word.kind == Kind::End {
                    self.queue.push_back(word);
                    return Ok(());
                }
                continue;
            }
            match (self.sources.bytes(word.text), depth.checked_sub(1)) {
                (b"if" | b"ifdef" | b"ifndef", _) => self.skip = Some(depth.saturating_add(1)),
                (b"endif", Some(outer)) => self.skip = Some(outer),
                (b"endif", None) if !self.grouped() => {
                    self.report(word.place, "error X1510", &[b"unexpected #endif"]);
                    self.drop_line();
                }
                (b"endif", None) => {
                    self.groups.pop();
                    self.resume();
                    return Ok(());
                }
                (b"else", None) => self.skipped_else(word.place),
                (b"elif", None) => start = self.skipped_elif(word.place)?,
                _ => {
                    self.drop_line();
                }
            }
        }
        Ok(())
    }

    /// 読み飛ばしを終える。
    ///
    /// # 契約
    /// - 後: 指令の後ろの字句は誤りにせず読み飛ばし、行の終わりは渡す @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    fn resume(&mut self) {
        self.skip = None;
        let end = self.plain();
        if end.ends() {
            self.queue.push_back(end);
        } else {
            self.abandon();
        }
    }

    /// 今読んでいるソースで始めた条件の組が残っているか。
    pub(super) fn grouped(&self) -> bool {
        self.groups.len() > self.file().base
    }

    /// 偽の枝を読み飛ばしているときの、位置 `word` の `#else`。
    ///
    /// # 契約
    /// - 後: 今までに真の枝が無ければ読み始める。組が無いか 2 つ目なら誤りにして読み飛ばし続ける @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Place))]
    fn skipped_else(&mut self, word: Place) {
        let open = self.grouped();
        let Some(group) = self.groups.last_mut().filter(|_| open) else {
            return self.report(word, "error X1509", &[b"unexpected #else"]);
        };
        if core::mem::replace(&mut group.last, true) {
            self.report(word, "error X1514", &[b"unexpected #else following #else"]);
        } else if !core::mem::replace(&mut group.taken, true) {
            self.resume();
        }
    }

    /// 偽の枝を読み飛ばしているときの、位置 `word` の `#elif`。
    ///
    /// # 契約
    /// - 拒む: 式が続けられなければ [`Stop`]
    /// - 後: 今までに真の枝が無いときだけ式を調べ、真なら読み始める。組が無ければ式の後ろで誤りにして読み飛ばし続ける。答えは、行を終わりまで読んだか @test(sake::guests d3dpreif::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Place) -> Result<bool, Stop>)]
    fn skipped_elif(&mut self, word: Place) -> Result<bool, Stop> {
        let group = self.groups.last().copied().filter(|_| self.grouped());
        if group.is_some_and(|group| group.last) {
            self.report(word, "error X1513", &[b"unexpected #elif following #else"]);
        } else if group.is_none_or(|group| !group.taken) {
            self.skip = None;
            let answer = condition::evaluate(self)?;
            if let Some(next) = answer.next {
                if group.is_none() && answer.value.is_some() {
                    self.report(next.place, "error X1508", &[b"unexpected #elif"]);
                }
                self.settle(next);
            }
            if group.is_some() && answer.value == Some(true) {
                if let Some(group) = self.groups.last_mut() {
                    group.taken = true;
                }
            } else {
                self.start_skip();
            }
            return Ok(true);
        }
        Ok(false)
    }
}

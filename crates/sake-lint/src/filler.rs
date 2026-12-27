//! 文書の決まり文句: 何も言わない契約の行を書かない。
//!
//! 文書は自由な文章なので、型で書けなくすることはできない。消し方 ([`strip`]) と検査は同じ関数を使い、
//! 消しても変わらないファイルが合う。検査はリポジトリ全体の規則にせず、PR が変えたファイルだけに当てる (`sake-ci scope`):
//! 古い main で緑になった PR が持ち込んだ行で、関係のない PR と main が落ちないようにする。消すのは次の行だけで、他の説明と、試験や証明の印 (`@test`・`@kani`) を
//! 持つ行は残す。
//!
//! - 「篩型で絞らない」で始まる段落 (全ての関数に篩型を求めていた頃の言い訳)。
//! - `# 契約` の節の、印の無い次の行: `変える:` (書き換える相手は署名の `&mut` が示す)、`拒む: なし`、
//!   `失敗: 何も変えない`、`失敗: 変えうる … 途中で止まる`。
//! - 上を消して条項が無くなった `# 契約` の見出し。

/// 文書の行なら、字下げと `///` より後。
fn doc(line: &str) -> Option<(&str, &str)> {
    let at = line.find("///")?;
    let (indent, rest) = line.split_at(at);
    let body = rest.strip_prefix("///")?;
    (indent.chars().all(char::is_whitespace) && !body.starts_with('/')).then_some((indent, body))
}

/// 印の無い条項が、何も言わないか。
fn says_nothing(item: &str) -> bool {
    let Some(clause) = item.trim().strip_prefix("- ") else { return false };
    if item.contains("@test(") || item.contains("@kani(") {
        return false;
    }
    clause.starts_with("変える:")
        || clause == "拒む: なし"
        || clause == "失敗: 何も変えない"
        || clause.starts_with("失敗: 変えうる") && clause.ends_with("途中で止まる")
}

/// 条項の続きの行か (字下げした、次の条項でない行)。
fn continues(body: &str) -> bool {
    body.starts_with("   ") && !body.trim().is_empty() && !body.trim_start().starts_with("- ")
}

/// 一続きの文書の行 `block` から決まり文句を除く。除くものが無ければ `None`。
fn trimmed<'a>(block: &[(&'a str, &'a str)]) -> Option<Vec<(&'a str, &'a str)>> {
    let mut kept: Vec<(&str, &str)> = Vec::new();
    let mut contract = false;
    let mut rest = block.iter().copied().peekable();
    while let Some((indent, body)) = rest.next() {
        let shown = body.trim();
        if shown.starts_with('#') {
            contract = shown == "# 契約";
        }
        if shown.starts_with("篩型で絞らない") {
            while rest.next_if(|(_, next)| !next.trim().is_empty() && !next.trim_start().starts_with(['-', '#'])).is_some() {}
            continue;
        }
        if contract && shown.starts_with("- ") {
            let mut item = vec![(indent, body)];
            while let Some(next) = rest.next_if(|(_, next)| continues(next)) {
                item.push(next);
            }
            let joined: String = item.iter().map(|(_, body)| *body).collect();
            if !says_nothing(&joined) {
                kept.append(&mut item);
            }
            continue;
        }
        kept.push((indent, body));
    }
    if kept.len() == block.len() {
        return None;
    }
    // 条項の無くなった見出し、続いた空行、終わりの空行を除く。
    let mut out: Vec<(&str, &str)> = Vec::new();
    let mut rest = kept.into_iter().peekable();
    while let Some((indent, body)) = rest.next() {
        if body.trim() == "# 契約" {
            let mut blank = Vec::new();
            while let Some(next) = rest.next_if(|(_, next)| next.trim().is_empty()) {
                blank.push(next);
            }
            if rest.peek().is_none_or(|(_, next)| next.trim().starts_with('#')) {
                continue;
            }
            out.push((indent, body));
            out.append(&mut blank);
            continue;
        }
        if body.trim().is_empty() && out.last().is_none_or(|(_, last)| last.trim().is_empty()) {
            continue;
        }
        out.push((indent, body));
    }
    while out.last().is_some_and(|(_, body)| body.trim().is_empty()) {
        out.pop();
    }
    Some(out)
}

/// ソース `text` から決まり文句を除いたものと、初めに除いた文書の始まりの行 (1 から)。除くものが無ければ `None`。
#[must_use]
pub fn strip(text: &str) -> Option<(String, usize)> {
    let mut out = String::with_capacity(text.len());
    let mut first = None;
    let mut lines = (1_usize..).zip(text.split_inclusive('\n')).peekable();
    while let Some((at, line)) = lines.next() {
        let Some(head) = doc(line.trim_end_matches('\n')) else {
            out.push_str(line);
            continue;
        };
        let mut block = vec![head];
        let mut whole = vec![line];
        while let Some(&(_, next)) = lines.peek() {
            let Some(next_doc) = doc(next.trim_end_matches('\n')) else { break };
            block.push(next_doc);
            whole.push(next);
            lines.next();
        }
        match trimmed(&block) {
            None => out.extend(whole),
            Some(kept) => {
                first.get_or_insert(at);
                for (indent, body) in kept {
                    out.extend([indent, "///", body, "\n"]);
                }
            }
        }
    }
    first.map(|line| (out, line))
}

#[cfg(test)]
mod tests {
    use super::strip;

    fn stripped(text: &str) -> String {
        strip(text).map_or_else(|| text.to_owned(), |(text, _)| text)
    }

    #[test]
    fn only_the_lines_that_say_nothing_go() {
        let source = "    /// 足す。\n    ///\n    /// # 契約\n    /// - 拒む: なし\n    /// - 後: 和 @test(sums)\n    /// - 変える: self\n    /// - 失敗: 変えうる self — 書く\n    ///   途中で止まる\n    ///\n    /// 篩型で絞らない: どの値でも\n    /// (そのまま渡すだけ)\n    fn add() {}\n";
        assert_eq!(stripped(source), "    /// 足す。\n    ///\n    /// # 契約\n    /// - 後: 和 @test(sums)\n    fn add() {}\n");
        assert_eq!(strip(source).map(|(_, line)| line), Some(1));
        assert_eq!(stripped("/// 読む。\n///\n/// # 契約\n/// - 変える: ctx\n///\n/// # 例\n/// - 変える: これは例\nfn f() {}\n"), "/// 読む。\n///\n/// # 例\n/// - 変える: これは例\nfn f() {}\n");
    }

    #[test]
    fn explanations_and_marked_lines_stay() {
        for text in [
            "/// # 契約\n/// - 拒む: 名前が無ければ `None`\n/// - 失敗: 変えうる self — 読んだ字句が残る\nfn f() {}\n",
            "/// # 契約\n/// - 失敗: 何も変えない @test(keeps)\n/// - 変える: self @kani(only_self)\nfn f() {}\n",
            "// 篩型で絞らない\nfn f() {}\n",
        ] {
            assert_eq!(strip(text), None, "{text}");
        }
    }
}

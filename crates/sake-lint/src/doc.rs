//! 台帳 (docs/*.toml・architecture.toml・compat/*.toml) を型として読む。
//!
//! 台帳は行ごとの文字列の処理で読まない。台帳の文字を読む道は [`load`] と [`load_under`] だけで、
//! 他の所が台帳のパスを `Repo::text`・`Repo::under` に渡すことと、ここの外で TOML を読むことは
//! lint `typed-ledgers` が拒む。TOML の構文の誤りは「読めない」、型 (欄の欠け・未知の欄・値の型)
//! の誤りは「台帳の形が違う」として、元のファイルの行を指して報告する。項目の行は
//! [`toml::Spanned`] から取る。

use serde::de::DeserializeOwned;

use crate::{Repo, Report};

pub(crate) use toml::Spanned;

/// `text` のバイトの位置 `at` がある行 (1 始まり)。
fn line_at(text: &str, at: usize) -> usize {
    let before = text.get(..at).unwrap_or(text);
    before.matches('\n').count().saturating_add(1)
}

/// 読んだ台帳と、その元の文字 (項目の行を求めるため)。
pub(crate) struct Loaded<'a, T> {
    /// 台帳の値。
    pub(crate) value: T,
    text: &'a str,
}

impl<T> Loaded<'_, T> {
    /// `spanned` の値が始まる行 (配列の表の項目なら、その見出しの行)。
    pub(crate) fn line<U>(&self, spanned: &Spanned<U>) -> usize {
        line_at(self.text, spanned.span().start)
    }
}

/// `path` の台帳を `T` として読む。読めなければ報告して `None`。
pub(crate) fn load<'a, T: DeserializeOwned>(repo: &'a Repo, path: &str, report: &mut Report) -> Option<Loaded<'a, T>> {
    let text = repo.text(path);
    parse(path, text, report).map(|value| Loaded { value, text })
}

/// `dir` の下の `.toml` の台帳を一つずつ `T` として読む。読めないものは報告して飛ばす。
pub(crate) fn load_under<'a, T: DeserializeOwned>(repo: &'a Repo, dir: &'a str, report: &mut Report) -> Vec<(&'a str, Loaded<'a, T>)> {
    let mut out = Vec::new();
    for (path, text) in repo.under(dir, ".toml") {
        if let Some(value) = parse(path, text, report) {
            out.push((path, Loaded { value, text }));
        }
    }
    out
}

/// `text` (ファイル `path` の内容) を `T` として読む。読めなければ報告して `None`。
fn parse<T: DeserializeOwned>(path: &str, text: &str, report: &mut Report) -> Option<T> {
    if let Err(error) = text.parse::<toml::Table>() {
        let at = error.span().map_or(1, |span| line_at(text, span.start));
        report.add(path, at, format!("読めない (TOML の構文): {}", error.message()));
        return None;
    }
    match toml::from_str::<T>(text) {
        Ok(value) => Some(value),
        Err(error) => {
            let at = error.span().map_or(1, |span| line_at(text, span.start));
            report.add(path, at, format!("台帳の形が違う: {}", error.message()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Item {
        id: String,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Ledger {
        item: Vec<Spanned<Item>>,
    }

    fn findings(text: &str) -> Vec<String> {
        let mut report = Report { rule: "t", findings: Vec::new() };
        let _: Option<Ledger> = parse("x.toml", text, &mut report);
        report.findings.iter().map(|finding| format!("{}: {}", finding.line, finding.message)).collect()
    }

    /// 項目の行は、その項目の見出し (`[[item]]`) の行を指す。
    #[test]
    fn an_item_points_at_its_own_lines() {
        let mut repo = Repo::default();
        repo.edit("x.toml", |_| "# c\n\n[[item]]\nid = \"a\"\n\n[[item]]\nid = \"b\"\n".to_owned());
        let mut report = Report { rule: "t", findings: Vec::new() };
        let Some(ledger) = load::<Ledger>(&repo, "x.toml", &mut report) else { panic!("読めない: {:?}", report.findings) };
        let lines: Vec<usize> = ledger.value.item.iter().map(|item| ledger.line(item)).collect();
        assert_eq!(lines, [3, 6]);
        assert_eq!(ledger.value.item.iter().map(|item| item.get_ref().id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    /// 構文の誤りと型の誤りを分けて、その行を指す。
    #[test]
    fn syntax_and_shape_errors_say_which_and_where() {
        let syntax = findings("[[item]]\nid = a\n");
        assert!(matches!(syntax.as_slice(), [one] if one.starts_with("2: 読めない")), "{syntax:?}");
        let unknown = findings("[[item]]\nid = \"a\"\n\n[[item]]\nid = \"b\"\nextra = 1\n");
        assert!(matches!(unknown.as_slice(), [one] if one.contains("台帳の形が違う") && one.contains("extra")), "{unknown:?}");
        let missing = findings("[[item]]\n");
        assert!(matches!(missing.as_slice(), [one] if one.contains("台帳の形が違う") && one.contains("id")), "{missing:?}");
        let wrong = findings("[[item]]\nid = 3\n");
        assert!(matches!(wrong.as_slice(), [one] if one.starts_with("2: 台帳の形が違う")), "{wrong:?}");
    }
}

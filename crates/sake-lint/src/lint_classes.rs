//! 規則 `lint-classes`: sake-lint の全ての規則を、型の番人・意味の不変条件・体裁・方針に分ける (レビュー 4db864a F09)。
//!
//! 規則が多すぎると、型で書けるのに文字列で守っている規則や、正しさに関わらない体裁の規則が紛れる。
//! 台帳 docs/lint-classes.tsv に全ての規則が一行ずつ分類と一緒に載り、番人の規則は守る型を書く。
//! clippy の設定で書けるものは clippy.toml へ移し (clippy-disallowed)、他の規則と同じことを守る規則は畳んだ。

use std::collections::BTreeMap;

use crate::{Repo, Report, Rule};

/// 分類の台帳。
pub(crate) const CLASSES: &str = "docs/lint-classes.tsv";

/// 規則の分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// 型・可視性・crate の依存が誤りを止め、規則はその型を緩める変更を止める。
    Guard,
    /// 実装の外の事実と照らす不変条件。
    Semantic,
    /// 書き方の決まり。
    Style,
    /// こたの決めた方針。
    Policy,
}

impl Class {
    /// 台帳の分類の語から。
    fn parse(word: &str) -> Option<Class> {
        match word {
            "番人" => Some(Class::Guard),
            "意味" => Some(Class::Semantic),
            "体裁" => Some(Class::Style),
            "方針" => Some(Class::Policy),
            _ => None,
        }
    }

    /// 三つ目の欄 (置き換え方・何の決まりか) を書くか。
    const fn explained(self) -> bool {
        match self {
            Class::Guard | Class::Style | Class::Policy => true,
            Class::Semantic => false,
        }
    }
}

/// 全ての規則が台帳に一度ずつ、分類と (要るなら) 説明と一緒に載る。
pub fn lint_classes(repo: &Repo, report: &mut Report) {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut last = "";
    for (at, line) in (1..).zip(repo.text(CLASSES).lines()) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, word, note] = fields.as_slice() else {
            report.add(CLASSES, at, format!("`{line}` は「規則<TAB>分類<TAB>説明」でない"));
            continue;
        };
        if line <= last {
            report.add(CLASSES, at, format!("`{id}` が順でない (LC_ALL=C sort)"));
        }
        last = line;
        if seen.insert(id, at).is_some() {
            report.add(CLASSES, at, format!("`{id}` が二度載る"));
        }
        if !crate::rules::RULES.iter().any(|rule| rule.id == *id) {
            report.add(CLASSES, at, format!("`{id}` という規則は無い (消した規則の行を消す)"));
        }
        match Class::parse(word) {
            None => report.add(CLASSES, at, format!("`{id}` の分類 `{word}` は 番人・意味・体裁・方針 のどれでもない")),
            Some(class) if class.explained() && note.is_empty() => report.add(CLASSES, at, format!("`{id}` は {word} なので、守る型か何の決まりかを書く")),
            Some(class) if !class.explained() && !note.is_empty() => report.add(CLASSES, at, format!("`{id}` は意味の規則なので三つ目の欄を空にする")),
            Some(_) => {}
        }
    }
    for rule in crate::rules::RULES {
        if !seen.contains_key(rule.id) {
            report.add(CLASSES, 1, format!("規則 `{}` が分類の台帳に無い", rule.id));
        }
    }
}

/// 自己試験: 規則の行を一つ消す。
fn dropped(repo: &mut Repo) {
    repo.edit(CLASSES, |text| text.lines().filter(|line| !line.starts_with("dup\t")).map(|line| format!("{line}\n")).collect());
}

/// 自己試験: 分類を誤る。
fn unknown_class(repo: &mut Repo) {
    repo.edit(CLASSES, |text| text.replace("file-size\t体裁\t", "file-size\t見た目\t"));
}

/// 自己試験: 番人の規則の守る型を消す。
fn unexplained(repo: &mut Repo) {
    repo.edit(CLASSES, |text| text.lines().map(|line| if line.starts_with("owned-state\t") { "owned-state\t番人\t\n".to_owned() } else { format!("{line}\n") }).collect());
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "lint-classes",
    kind: crate::Kind::Ledger,
    about: "sake-lint の全ての規則が docs/lint-classes.tsv に一度ずつ、型の番人・意味の不変条件・体裁・方針のどれかと一緒に載り、番人の規則は守る型を書く",
    check: lint_classes,
    breaks: &[dropped, unknown_class, unexplained],
};

//! 名前の区切りと比べ方。

use crate::{Answer, Case, Failure, Refusal, Rules};

/// 名前の比べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    /// バイト列のまま比べる。
    Exact,
    /// 大文字と小文字を区別しない (ASCII の名前だけ)。
    FoldCase,
}

/// 比べるための形にした名前の一区切り。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Name(Box<[u8]>);

/// 名前の一区切りの指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// 普通の名前。
    Named(Name),
    /// `.`。
    Here,
    /// `..`。
    Up,
}

/// 名前の一区切りと、後ろに `/` があったか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) part: Part,
    pub(crate) slash: bool,
}

/// 一区切りの指すもの。
///
/// # 契約
/// - 拒む: 長すぎるか、比べ方を確かめていない文字があれば `Failure::Unmeasured`
/// - 後: `.` と `..` はその意味、他は比べるための形
#[flux_rs::spec(fn(&Rules, &[u8]) -> Result<Part, Failure>)]
fn part(rules: &Rules, bytes: &[u8]) -> Answer<Part> {
    match bytes {
        b"." => return Ok(Part::Here),
        b".." => return Ok(Part::Up),
        _ => {}
    }
    if bytes.len() > rules.name_max {
        return Err(Failure::Unmeasured(Case::LongName));
    }
    let name: Box<[u8]> = match rules.names {
        Names::Exact => bytes.into(),
        Names::FoldCase if bytes.is_ascii() => bytes.to_ascii_lowercase().into(),
        Names::FoldCase => return Err(Failure::Unmeasured(Case::NameBytes)),
    };
    Ok(Part::Named(Name(name)))
}

/// 名前を区切り、後ろから順に並べる (次にたどる区切りが最後)。
///
/// # 契約
/// - 拒む: 空なら `Refusal::NoEntry`、長すぎるか、比べ方を確かめていない文字があれば `Failure::Unmeasured`
/// - 後: 空でない区切りの全て。`/` だけなら空
#[flux_rs::spec(fn(&Rules, &[u8]) -> Result<Vec<Step>, Failure>)]
pub(crate) fn parts(rules: &Rules, path: &[u8]) -> Answer<Vec<Step>> {
    if path.is_empty() {
        return Err(Refusal::NoEntry.into());
    }
    if path.len() > rules.path_max {
        return Err(Failure::Unmeasured(Case::LongName));
    }
    let (mut steps, mut piece) = (Vec::new(), Vec::new());
    for byte in path {
        if *byte != b'/' {
            piece.push(*byte);
        } else if !piece.is_empty() {
            steps.push(Step { part: part(rules, &piece)?, slash: true });
            piece.clear();
        }
    }
    if !piece.is_empty() {
        steps.push(Step { part: part(rules, &piece)?, slash: false });
    }
    steps.reverse();
    Ok(steps)
}

//! 名前の区切りと比べ方。

use crate::{Answer, Case, Failure, Manner, Refusal, Rules};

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

impl Name {
    /// 比べるための形のバイト列。
    ///
    /// # 契約
    /// - 後: 比べ方が `Names::Exact` なら、付けたときの名前
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    pub(crate) const fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// 名前の一区切りの指すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// 普通の名前。
    Named(Name),
    /// `.`。
    Here,
    /// `..`。
    Up,
    /// 長さの上限を超える名前。
    Long,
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
/// - 拒む: 長すぎる名前の断り方か、比べ方を確かめていなければ `Failure::Unmeasured`
/// - 後: `.` と `..` はその意味、長すぎれば `Part::Long`、他は比べるための形
#[flux_rs::spec(fn(&Rules, &[u8]) -> Result<Part, Failure>)]
fn part(rules: &Rules, bytes: &[u8]) -> Answer<Part> {
    match bytes {
        b"." => return Ok(Part::Here),
        b".." => return Ok(Part::Up),
        _ => {}
    }
    if bytes.len() > rules.name_max {
        return match rules.manner {
            Manner::Xnu => Err(Failure::Unmeasured(Case::LongName)),
            Manner::Linux => Ok(Part::Long),
        };
    }
    let name: Box<[u8]> = match rules.names {
        Names::Exact => bytes.into(),
        Names::FoldCase if bytes.is_ascii() => bytes.to_ascii_lowercase().into(),
        Names::FoldCase => return Err(Failure::Unmeasured(Case::NameBytes)),
    };
    Ok(Part::Named(Name(name)))
}

/// 名前の全体の長さを確かめる。
///
/// # 契約
/// - 拒む: 空なら `Refusal::NoEntry`、長すぎれば `Refusal::TooLong`、断り方を確かめていなければ `Failure::Unmeasured`
/// - 後: 長さは 1 から上限まで
#[flux_rs::spec(fn(&Rules, &[u8]) -> Result<(), Failure>)]
pub(crate) const fn whole(rules: &Rules, path: &[u8]) -> Answer<()> {
    if path.is_empty() {
        return Err(Failure::Refused(Refusal::NoEntry));
    }
    if path.len() <= rules.path_max {
        return Ok(());
    }
    match rules.manner {
        Manner::Xnu => Err(Failure::Unmeasured(Case::LongName)),
        Manner::Linux => Err(Failure::Refused(Refusal::TooLong)),
    }
}

/// 名前を区切り、後ろから順に並べる (次にたどる区切りが最後)。
///
/// # 契約
/// - 拒む: 空なら `Refusal::NoEntry`、全体が長すぎれば `Refusal::TooLong`、断り方か比べ方を確かめていなければ `Failure::Unmeasured`
/// - 後: 空でない区切りの全て。`/` だけなら空
#[flux_rs::spec(fn(&Rules, &[u8]) -> Result<Vec<Step>, Failure>)]
pub(crate) fn parts(rules: &Rules, path: &[u8]) -> Answer<Vec<Step>> {
    whole(rules, path)?;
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

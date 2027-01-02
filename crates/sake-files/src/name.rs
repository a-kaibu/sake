//! 名前の区切りと比べ方。

use sake_apfs_names::Unusable;

use crate::{Answer, Case, Failure, Manner, Refusal, Rules};

/// 名前の比べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    /// バイト列のまま比べる。
    Exact,
    /// macOS の APFS の通り、正準分解と大文字小文字の畳み込みをした形で比べる ([`sake_apfs_names`])。
    FoldCase,
}

/// 名前の一区切り。比べるのは比べるための形だけで、書かれた綴りは別に覚える。
#[derive(Clone, Debug)]
pub(crate) struct Name {
    key: Box<[u8]>,
    spelled: Box<[u8]>,
}

impl Name {
    /// 比べるための形のバイト列。
    pub(crate) const fn bytes(&self) -> &[u8] {
        &self.key
    }

    /// 十進の番号の名前。
    pub(crate) fn decimal(number: i32) -> Name {
        let text: Box<[u8]> = number.to_string().into_bytes().into();
        Name { key: text.clone(), spelled: text }
    }

    /// 書かれた綴り。
    pub(crate) const fn spelled(&self) -> &[u8] {
        &self.spelled
    }

    /// 名前の無いファイル `number` を、`/proc` が見せる名前 (Linux の `#番号`)。どの名前を引いても当たらない。
    pub(crate) fn unnamed(number: u64) -> Name {
        let spelled: Box<[u8]> = format!("#{number}").into_bytes().into();
        Name { key: spelled.clone(), spelled }
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Name) -> bool {
        self.key == other.key
    }
}

impl Eq for Name {}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Name) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    fn cmp(&self, other: &Name) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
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
    /// 作れない名前 (UTF-8 でないか、割り当ての無い番号を含む)。
    Unusable,
}

/// 名前の一区切りと、後ろに `/` があったか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) part: Part,
    pub(crate) slash: bool,
}

/// 一区切りの指すもの。
fn part(rules: &Rules, bytes: &[u8]) -> Answer<Part> {
    match bytes {
        b"." => return Ok(Part::Here),
        b".." => return Ok(Part::Up),
        _ => {}
    }
    // (APFS は UTF-16 の単位で数え、tmpfs はバイトで数える)
    let long = match rules.names {
        Names::Exact => bytes.len() > rules.name_max,
        Names::FoldCase => sake_apfs_names::too_long(bytes),
    };
    if long {
        return Ok(Part::Long);
    }
    let name: Box<[u8]> = match rules.names {
        Names::Exact => bytes.into(),
        Names::FoldCase => match sake_apfs_names::key(bytes) {
            Ok(key) => key.into(),
            Err(Unusable::Illegal) => return Ok(Part::Unusable),
            Err(Unusable::Unmeasured) => return Err(Failure::Unmeasured(Case::NameBytes)),
        },
    };
    Ok(Part::Named(Name { key: name, spelled: bytes.into() }))
}

/// 名前の全体の長さを確かめる。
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

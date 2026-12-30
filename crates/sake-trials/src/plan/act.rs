//! 台本の一手: 入力と、待つ画面。

use super::*;

/// 入れる操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 着いた画面のウィンドウの中の位置を、左のボタンで押して離す。
    Click {
        /// 左からの位置。
        x: u32,
        /// 上からの位置。
        y: u32,
    },
    /// キーを押して離す。
    Key {
        /// 仮想キー。
        vk: u32,
        /// 走査コード。
        scan: u32,
    },
}

impl std::fmt::Display for Act {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Click { x, y } => write!(f, "click {x} {y}"),
            Self::Key { vk, scan } => write!(f, "key {vk} {scan}"),
        }
    }
}

/// 着く画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    /// 画面の名前。
    pub name: String,
    /// 動かない間 (ミリ秒)。
    pub still: u32,
    /// 着くまでの期限 (ミリ秒)。
    pub within: u32,
    /// 着くまで繰り返す操作と、その間隔 (ミリ秒)。
    pub every: Option<(NonZeroU32, Act)>,
}

/// 台本の一手。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 待つ (ミリ秒)。
    Wait(u32),
    /// 操作を入れる。
    Act(Act),
    /// 画面に着く。
    Arrive(Goal),
}

/// ミリ秒か位置かキーの番号。
pub(super) fn number(text: &str) -> Result<u32, String> {
    text.parse().map_err(|_| format!("数でない: {text}"))
}

pub(super) fn act(words: &[&str], arrived: bool) -> Result<Act, String> {
    match words {
        ["click", _, _] if !arrived => Err("click の前に着いた画面が無い".to_owned()),
        ["click", x, y] => Ok(Act::Click { x: number(x)?, y: number(y)? }),
        ["key", vk, scan] => Ok(Act::Key { vk: number(vk)?, scan: number(scan)? }),
        _ => Err(format!("操作でない: {}", words.join(" "))),
    }
}

pub(super) fn goal(name: &str, limits: &[&str], every: Option<(NonZeroU32, Act)>) -> Result<Goal, String> {
    let (mut still, mut within) = (None, None);
    for word in limits {
        let (key, value) = word.split_once('=').ok_or_else(|| format!("読めない語: {word}"))?;
        let limit = match key {
            "still" => &mut still,
            "within" => &mut within,
            _ => return Err(format!("読めない語: {word}")),
        };
        if limit.replace(number(value)?).is_some() {
            return Err(format!("二度目の語: {word}"));
        }
    }
    let goal = Goal { name: name.to_owned(), still: still.unwrap_or(2000), within: within.unwrap_or(60_000), every };
    let named = name.starts_with(|first: char| first.is_ascii_lowercase()) && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-');
    if !named {
        return Err(format!("使えない画面の名前: {name}"));
    }
    if goal.within <= goal.still { Err("within が still より長くない".to_owned()) } else { Ok(goal) }
}

/// 手順のある行の語 (注釈を除く)。
pub(super) fn words(line: &str) -> Vec<&str> {
    line.split('#').next().unwrap_or_default().split_whitespace().collect()
}

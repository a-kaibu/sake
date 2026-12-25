//! 体験版が題名の画面まで動くか。node/stage.mjs の報告から決め、台帳 (docs/trial-stages.tsv) と照らす。

use std::collections::BTreeMap;

use crate::plan::TITLE;
use crate::table::lines;

/// 届いた段。題名の画面は、本編が動くことを示さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// 題名の画面の前。
    None,
    /// 題名の画面。
    Title,
}

impl Stage {
    /// 台帳に書く名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Title => "title",
        }
    }
}

/// 読み終えた報告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reached {
    /// 届いた段。
    pub stage: Stage,
    /// 着いた画面の後の行 (どこで何を待って、どう終わったか)。
    pub stopped: String,
}

/// 実時間の上限で止めた実行の報告。
#[must_use]
pub fn timed_out(seconds: u32) -> Reached {
    Reached { stage: Stage::None, stopped: format!("実時間の上限 {seconds} 秒で止めた") }
}

/// 報告 (`sake::host::scenes::Scenes::report`) から届いた段を決める。台本の状態と実行の終わり方は必ず最後にあるので、無ければ測定の欠落で、
/// `None`。
#[must_use]
pub fn reached(report: &str) -> Option<Reached> {
    let (arrived, rest): (Vec<&str>, Vec<&str>) = report.lines().partition(|line| line.starts_with("arrive "));
    let [stand, end] = rest[..] else { return None };
    let whole = (stand == "done" || stand.starts_with("late ") || stand.starts_with("waiting ")) && (end == "exited" || (end.starts_with("stopped ") && end.ends_with(" 命令)")));
    let titled = arrived.iter().any(|line| line.split(' ').nth(1) == Some(TITLE));
    whole.then(|| Reached { stage: if titled { Stage::Title } else { Stage::None }, stopped: format!("{stand}; {end}") })
}

/// 台帳を読む。
///
/// # Errors
///
/// 体験版と段の組でない行。
pub fn ledger(text: &str) -> Result<BTreeMap<String, Stage>, String> {
    let mut found = BTreeMap::new();
    for fields in lines(text) {
        let stage = match fields[..] {
            [_, "none"] => Some(Stage::None),
            [_, "title"] => Some(Stage::Title),
            _ => None,
        };
        let (Some(sha), Some(stage)) = (fields.first(), stage) else { return Err(format!("段の台帳の、読めない行: {}", fields.join("\t"))) };
        if found.insert((*sha).to_owned(), stage).is_some() {
            return Err(format!("段の台帳に {sha} が二度ある"));
        }
    }
    Ok(found)
}

/// 台帳を、体験版の順 `order` で書く。
#[must_use]
pub fn write_ledger<'a>(order: impl Iterator<Item = &'a str>, stages: &BTreeMap<String, Stage>) -> String {
    let rows = order.filter_map(|sha| stages.get(sha).map(|stage| format!("{sha}\t{}\n", stage.name())));
    std::iter::once("# 体験版ごとに今届いている段 (none・title)。sake-trials stages --update で書き直す\n".to_owned()).chain(rows).collect()
}

/// 台帳の段 `want` と届いた段 `got` の比べ。後退だけが `Err`。
///
/// # Errors
///
/// 台帳に無いか、台帳より手前で止まった。
pub fn verdict(want: Option<Stage>, got: Stage) -> Result<&'static str, &'static str> {
    match want {
        None => Err("台帳に無い"),
        Some(want) if got < want => Err("後退"),
        Some(want) if got > want => Ok("前進"),
        Some(_) => Ok("同じ"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Stage, ledger, reached, verdict, write_ledger};

    #[test]
    fn the_title_screen_decides() {
        for (report, stage, stopped) in [
            ("arrive logo 7\nlate arrive menu 違う升 700 差の和 9\nstopped Halted (3 命令)\n", Stage::None, "late arrive menu 違う升 700 差の和 9; stopped Halted (3 命令)"),
            ("arrive logo 7\narrive title 9\ndone\nstopped Halted (3 命令)\n", Stage::Title, "done; stopped Halted (3 命令)"),
            ("waiting arrive menu\nexited\n", Stage::None, "waiting arrive menu; exited"),
        ] {
            let got = reached(report).unwrap();
            assert_eq!((got.stage, got.stopped.as_str()), (stage, stopped));
        }
    }

    #[test]
    fn a_truncated_report_is_not_a_measurement() {
        for report in ["", "arrive title 9\n", "waiting arrive menu\n", "done\nstopped Halted (3\n", "arrive title 9\nexited\n"] {
            assert_eq!(reached(report), None, "{report:?}");
        }
    }

    #[test]
    fn only_a_step_back_fails() {
        for (want, got, fine) in [(Some(Stage::Title), Stage::Title, true), (Some(Stage::None), Stage::Title, true), (Some(Stage::Title), Stage::None, false), (None, Stage::Title, false)] {
            assert_eq!(verdict(want, got).is_ok(), fine, "{want:?} {got:?}");
        }
    }

    #[test]
    fn the_ledger_is_read_back() {
        let read = ledger("# 注釈\nb\ttitle\na\tnone\n").unwrap();
        assert_eq!(ledger(&write_ledger(["b", "a", "c"].into_iter(), &read)).unwrap(), read);
        for broken in ["a\tstory\n", "a\n", "a\tnone\na\ttitle\n"] {
            assert!(ledger(broken).is_err(), "{broken:?}");
        }
    }
}

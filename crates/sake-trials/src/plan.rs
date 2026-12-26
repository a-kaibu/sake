//! 体験版の場面: 決めた操作を入れ、Windows 実機と同じ題名の画面に着くかを決める台本。題名の画面から先は進めない。
//!
//! 体験版ごとに docs/trial-scenes/<sha>/plan.txt (台本) と windows.txt (同じ台本を Windows 実機で動かしたときの画面) を置く。sake の側は、二つから
//! 作った [`program`] を動かす。判定しない体験版には、代わりに理由を書いた excluded.txt だけを置く。
//!
//! 台本は一行に一つ。`#` から後は読まない。最後の行は題名の画面 `title` に着く arrive か until。
//!
//! ```text
//! wait MS                                  MS ミリ秒待つ
//! click X Y                                着いた画面のウィンドウの中 (X, Y) を左のボタンで押して離す
//! key VK SCAN                              仮想キー VK (走査コード SCAN) を押して離す
//! arrive NAME [still=MS] [within=MS]       画面 NAME に着く
//! until NAME MS click X Y [still=] [within=]
//! until NAME MS key VK SCAN [still=] [within=]
//!                                          NAME に着くまで、MS ミリ秒ごとに操作を繰り返す
//! ```
//!
//! Windows では、前の操作の後に前の画面と違う画面が出て still の間 (既定 2000) 動かなくなった画面を NAME として記録する。sake では、その記録と同じ
//! 画面が still の間続けば着いたとする。within (既定 60000) までに着かなければ止める。画面は升の平均の色 ([`Grid`]) で比べ、絵は置かない。

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use sake_raster::grid::{Grid, Part, Same};
use sha2::{Digest as _, Sha256};

/// 最後に着く、題名の画面の名前。
pub const TITLE: &str = "title";
/// 同じ画面とみなす境。差の和は、色一つ当たりの平均 6。
pub const SAME: Same = Same { gap: 24, cells: 30, total: 13_824 };
/// 一色とみなす、升の色の差。
pub const BLANK: u8 = 6;
/// 升の色の行の数。
const ROWS: usize = 24;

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
fn number(text: &str) -> Result<u32, String> {
    text.parse().map_err(|_| format!("数でない: {text}"))
}

fn act(words: &[&str], arrived: bool) -> Result<Act, String> {
    match words {
        ["click", _, _] if !arrived => Err("click の前に着いた画面が無い".to_owned()),
        ["click", x, y] => Ok(Act::Click { x: number(x)?, y: number(y)? }),
        ["key", vk, scan] => Ok(Act::Key { vk: number(vk)?, scan: number(scan)? }),
        _ => Err(format!("操作でない: {}", words.join(" "))),
    }
}

fn goal(name: &str, limits: &[&str], every: Option<(NonZeroU32, Act)>) -> Result<Goal, String> {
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
fn words(line: &str) -> Vec<&str> {
    line.split('#').next().unwrap_or_default().split_whitespace().collect()
}

/// 台本を読む。
///
/// # Errors
///
/// 読めない行の番号と理由。
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let (mut steps, mut names) = (Vec::new(), BTreeSet::new());
    for (number_of_line, line) in (1_u32..).zip(text.lines()) {
        let arrived = !names.is_empty();
        let step = match words(line)[..] {
            [] => continue,
            ["wait", ms] => number(ms).map(Step::Wait),
            ["arrive", name, ref limits @ ..] => goal(name, limits, None).map(Step::Arrive),
            ["until", name, every, a, b, c, ref limits @ ..] => every.parse().map_err(|_| format!("1 以上の間隔でない: {every}")).and_then(|every| goal(name, limits, Some((every, act(&[a, b, c], arrived)?)))).map(Step::Arrive),
            ref words => act(words, arrived).map(Step::Act),
        };
        let step = step.map_err(|why| format!("{number_of_line} 行: {why}"))?;
        if let Step::Arrive(goal) = &step
            && !names.insert(goal.name.clone())
        {
            return Err(format!("{number_of_line} 行: 二度目の画面の名前: {}", goal.name));
        }
        steps.push(step);
    }
    match steps.last() {
        Some(Step::Arrive(goal)) if goal.name == TITLE => Ok(steps),
        _ => Err(format!("最後が題名の画面 {TITLE} に着く手順でない")),
    }
}

/// 台本の手順と、動かす画面の大きさのダイジェスト。注釈と空白の違いでは撮り直さない。
///
/// within も入れない: 着いた画面の記録は期限では変わらず、sake の仮想の時刻は Windows より遅く進むことがあるので、期限だけを延ばせる。ウィンドウを
/// 画面に合わせて縮めるゲームがあるので、Windows と sake は同じ大きさの画面で動かす。
#[must_use]
pub fn digest(plan: &str, desktop: &str) -> String {
    let mut text = desktop.to_owned();
    for line in plan.lines() {
        let kept: Vec<&str> = words(line).into_iter().filter(|word| !word.starts_with("within=")).collect();
        if !kept.is_empty() {
            text.push('\n');
            text.push_str(&kept.join(" "));
        }
    }
    Sha256::digest(text).iter().take(8).map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().concat()
}

/// Windows 実機で着いた画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// 大きさ (`幅x高さ`)。
    pub size: String,
    /// 升の色。
    pub cells: Grid,
}

/// Windows 実機の記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// 動かした台本と画面の大きさの [`digest`]。
    pub plan: String,
    /// 着いた画面 (名前と)。
    pub screens: BTreeMap<String, Screen>,
}

impl Record {
    /// 記録のテキスト。画面は台本の順に書く。
    #[must_use]
    pub fn write(&self, steps: &[Step]) -> String {
        let mut text = format!("# Windows 実機の画面 (sake-trials record が書く): screen <名前> <幅>x<高さ> の後に、升の行ごとの色 (青・緑・赤の 16 進)\nplan {}\n", self.plan);
        for (name, screen) in order(steps).filter_map(|name| Some((name, self.screens.get(name)?))) {
            text.push_str(&format!("screen {name} {}\n", screen.size));
            let hex = screen.cells.hex();
            for row in hex.as_bytes().chunks(hex.len() / ROWS) {
                text.push_str(&String::from_utf8_lossy(row));
                text.push('\n');
            }
        }
        text
    }

    /// 記録を読む。
    ///
    /// # Errors
    ///
    /// 記録の形でない行。
    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
        let plan = lines.next().and_then(|line| line.strip_prefix("plan ")).filter(|digest| digest.len() == 16).ok_or("記録に台本のダイジェストが無い")?;
        let mut screens = BTreeMap::new();
        while let Some(line) = lines.next() {
            let broken = || format!("記録の形でない行: {line:.60}");
            let ["screen", name, size] = line.split(' ').collect::<Vec<_>>()[..] else { return Err(broken()) };
            let cells = Grid::read(&lines.by_ref().take(ROWS).collect::<String>()).map_err(|why| format!("{}: {why}", broken()))?;
            if screens.insert(name.to_owned(), Screen { size: size.to_owned(), cells }).is_some() {
                return Err(broken());
            }
        }
        Ok(Self { plan: plan.to_owned(), screens })
    }
}

/// 着く画面の名前 (台本の順)。
fn order(steps: &[Step]) -> impl Iterator<Item = &str> {
    steps.iter().filter_map(|step| if let Step::Arrive(goal) = step { Some(goal.name.as_str()) } else { None })
}

/// 台本 `plan` と記録 `record` から、sake の動かす台本 (形は `sake::host::scenes`) を作る。`desktop` は sake の動かす画面の大きさ。
///
/// # Errors
///
/// 台本か記録が読めないか、記録が今の台本のものでないか、記録の画面では進んだかを見分けられない。
pub fn program(plan: &str, record: &str, desktop: &str) -> Result<String, String> {
    let (steps, record) = (parse(plan)?, Record::read(record)?);
    if record.plan != digest(plan, desktop) {
        return Err(format!("記録が今の台本を {desktop} の画面で動かしたものでない (Windows で撮り直す)"));
    }
    if order(&steps).collect::<BTreeSet<_>>() != record.screens.keys().map(String::as_str).collect() {
        return Err("記録の画面が台本と違う".to_owned());
    }
    let mut text = format!("same {} {} {}\ndesktop {desktop}\n", SAME.gap, SAME.cells, SAME.total);
    let mut before: Option<&Screen> = None;
    for step in &steps {
        match step {
            Step::Wait(ms) => text.push_str(&format!("wait {ms}\n")),
            Step::Act(act) => text.push_str(&format!("do {act}\n")),
            Step::Arrive(Goal { name, still, within, every }) => {
                let screen = record.screens.get(name).ok_or("記録の画面が台本と違う")?;
                if screen.cells.is_blank(BLANK) {
                    return Err(format!("一色の画面は場面を見分けられない: {name}"));
                }
                if before.replace(screen).is_some_and(|before| before.size == screen.size && before.cells.is(&screen.cells, &Part::whole(), SAME)) {
                    return Err(format!("画面 {name} が前の画面と同じとみなされ、進んだかを見分けられない"));
                }
                let (kind, tail) = every.map_or_else(|| ("arrive", String::new()), |(every, act)| ("until", format!(" {every} {act}")));
                text.push_str(&format!("{kind} {name} {} {still} {within} {}{tail}\n", screen.size, screen.cells.hex()));
            }
        }
    }
    Ok(text)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Act, BLANK, Grid, Record, SAME, Screen, Step, digest, order, parse, program};

    const DESKTOP: &str = "1024x768";
    const PLAN: &str = "wait 5   # 起動の画面
key 13 28
arrive logo
click 10 20
arrive menu still=500 within=9000
until title 700 click 1 2
";

    /// 左の半分が色 `a`、右の半分が色 `b` の画面。
    pub(crate) fn half(a: u8, b: u8) -> Grid {
        let row: Vec<u8> = [a, b].into_iter().flat_map(|color| vec![color; 16 * 4]).collect();
        Grid::of(sake_raster::geom::Size { width: 32, height: 24 }, &row.repeat(24)).unwrap()
    }

    fn record(plan: &str, desktop: &str, screens: &[(&str, Grid)]) -> String {
        let screens = screens.iter().map(|(name, cells)| ((*name).to_owned(), Screen { size: "640x480".to_owned(), cells: cells.clone() })).collect();
        Record { plan: digest(plan, desktop), screens }.write(&parse(PLAN).unwrap())
    }

    fn screens() -> [(&'static str, Grid); 3] {
        [("logo", half(0, 90)), ("menu", half(90, 0)), ("title", half(0, 200))]
    }

    #[test]
    fn a_plan_is_read_into_steps() {
        let steps = parse(PLAN).unwrap();
        assert_eq!(steps[..2], [Step::Wait(5), Step::Act(Act::Key { vk: 13, scan: 28 })]);
        assert_eq!(order(&steps).collect::<Vec<_>>(), ["logo", "menu", "title"]);
        let limits: Vec<_> = steps.iter().filter_map(|step| if let Step::Arrive(goal) = step { Some((goal.still, goal.within, goal.every.map(|(every, act)| (every.get(), act)))) } else { None }).collect();
        assert_eq!(limits, [(2000, 60_000, None), (500, 9000, None), (2000, 60_000, Some((700, Act::Click { x: 1, y: 2 })))]);
    }

    #[test]
    fn a_broken_plan_is_refused() {
        for (from, to) in [
            ("arrive logo\n", ""),
            ("key 13 28", "click 1 2"),
            ("arrive menu", "arrive logo"),
            ("arrive menu", "arrive Menu"),
            ("still=500", "still=x"),
            ("still=500", "hold=5"),
            ("still=500", "still=5 still=5"),
            ("within=9000", "within=400"),
            ("until title 700", "until title 0"),
            ("wait 5", "sleep 5"),
            ("until title 700 click 1 2\n", ""),
            ("until title", "until story"),
            ("until title 700 click 1 2\n", "arrive title\nclick 1 2\n"),
        ] {
            assert!(PLAN.contains(from) && parse(&PLAN.replace(from, to)).is_err(), "{to:?}");
        }
    }

    #[test]
    fn the_steps_without_their_deadlines_make_the_digest() {
        let base = digest(PLAN, DESKTOP);
        assert_eq!(digest("# 台本\n\nwait  5\narrive title within=9", DESKTOP), digest("wait 5\narrive title", DESKTOP));
        for (from, to, same) in [("wait 5 ", "wait 6 ", false), ("within=9000", "within=90000", true), ("still=500", "still=600", false)] {
            assert_eq!(digest(&PLAN.replace(from, to), DESKTOP) == base, same, "{to}");
        }
        assert_ne!(digest(PLAN, "800x600"), base);
    }

    #[test]
    fn a_record_is_read_back() {
        let text = record(PLAN, DESKTOP, &screens());
        assert_eq!(Record::read(&text).unwrap().write(&parse(PLAN).unwrap()), text);
        let cut: String = text.chars().take(text.len() / 2).collect();
        for broken in [text.replace("plan ", "plan x"), text.replace("screen menu", "screen logo"), cut, String::new()] {
            assert!(Record::read(&broken).is_err());
        }
    }

    #[test]
    fn a_record_that_cannot_tell_the_scenes_makes_no_program() {
        let with_title = |title: Grid| record(PLAN, DESKTOP, &[screens()[0].clone(), screens()[1].clone(), ("title", title)]);
        for (plan, record, why) in [
            (PLAN.replace("wait 5", "wait 6"), record(PLAN, DESKTOP, &screens()), "撮り直す"),
            (PLAN.to_owned(), record(PLAN, "1920x1080", &screens()), "1024x768 の画面で動かしたものでない"),
            (PLAN.to_owned(), record(PLAN, DESKTOP, &screens()[..2]), "台本と違う"),
            (PLAN.to_owned(), with_title(half(90, 1)), "進んだかを見分けられない"),
            (PLAN.to_owned(), with_title(half(7, 7 + BLANK)), "一色"),
        ] {
            assert!(program(&plan, &record, DESKTOP).unwrap_err().contains(why), "{why}");
        }
    }

    #[test]
    fn the_program_is_what_sake_reads() {
        let text = program(PLAN, &record(PLAN, DESKTOP, &screens()), DESKTOP).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..4], ["same 24 30 13824", "desktop 1024x768", "wait 5", "do key 13 28"]);
        assert_eq!(lines[4], format!("arrive logo 640x480 2000 60000 {}", half(0, 90).hex()));
        assert_eq!(lines[7], format!("until title 640x480 2000 60000 {} 700 click 1 2", half(0, 200).hex()));
        assert_eq!(lines.len(), 8);
        // sake の試験 (crates/sake-host-native/tests/scenes.rs) が読む台本の境は、ここと同じ。
        assert_eq!(include_str!("../../sake-host-native/tests/scenes/program.txt").lines().next(), Some(lines[0]));
        assert_eq!(SAME.total, 6 * 32 * 24 * 3);
    }
}

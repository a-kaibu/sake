//! 毎時の main の run の変更の起点を、落ちた run の先へ進めるために、落ちた試験と Windows の照合のゲストを次の run へ足す。
//!
//! 起点が最後に通った run のままだと、一つ落ちるたびに範囲が広がって全件になり、runner を使い続けた。先へ進めるのは、落ちたジョブの全てから
//! 落ちたものの名前を読めたときだけ: ビルドの失敗のように一部が走らないまま落ちた run は、次の run が同じ範囲を確かめ直す。

use std::collections::BTreeSet;

use crate::map::Test;
use crate::pick::Choice;
use crate::suite::Picked;

/// 次の run へ足すもの。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Again {
    /// 落ちた試験。
    pub tests: BTreeSet<Test>,
    /// 記録と違った Windows の照合のゲスト。
    pub guests: BTreeSet<String>,
    /// 篩型の検査が落ちたので、全てを検査し直す。
    pub flux: bool,
    /// kikizake の照合が落ちたので、全てのスイートを照らし直す。
    pub kikizake: bool,
}

/// sake の単体試験を走らせる実行ファイル。選ぶときの名前は `sake`。
const UNIT: (&str, &str) = ("sake-unit::unit", "sake");

/// nextest が落ちた試験を言う行の印。
const FAILED: [&str; 4] = [" FAIL [", " TIMEOUT [", " SIGSEGV [", " ABORT ["];

/// `line` の端末の色の指定を除いたもの。
fn plain(line: &str) -> String {
    let mut parts = line.split('\u{1b}');
    let first = parts.next().unwrap_or("").to_owned();
    parts.fold(first, |mut text, part| {
        text.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
        text
    })
}

/// nextest の行の言う、落ちた試験。
fn failed_test(line: &str) -> Option<Test> {
    let (_, after) = FAILED.iter().find_map(|mark| line.split_once(mark))?;
    let (_, after) = after.split_once(']')?;
    // 何番目かの印 `( 3/10)` は、空白を含む。
    let after = after.trim_start();
    let after = after.strip_prefix('(').and_then(|counted| counted.split_once(')')).map_or(after, |(_, rest)| rest);
    let mut words = after.split_whitespace();
    let (binary, name) = (words.next()?, words.next()?);
    let binary = if binary == UNIT.0 { UNIT.1 } else { binary };
    Some(Test { binary: binary.to_owned(), name: name.to_owned() })
}

/// 記録 `log` の言う、落ちた試験。
pub(crate) fn failed_tests(log: &str) -> impl Iterator<Item = Test> {
    log.lines().filter_map(|line| failed_test(&plain(line)))
}

impl Again {
    /// 落ちたジョブ `job` の記録 `log` から足す。そのジョブで落ちたものを全て読めたら真。
    pub fn read(&mut self, job: &str, log: &str) -> bool {
        let lines: Vec<String> = log.lines().map(plain).collect();
        let said = |words: &str| lines.iter().any(|line| line.contains(words));
        if job == "flux" {
            self.flux = true;
            true
        } else if job == "windows" {
            let before = self.guests.len();
            let names = lines.iter().filter_map(|line| line.split_once("Windows 実機 の ")?.1.split_once(" が記録と違う"));
            let found: Vec<String> = names.map(|(name, _)| name.to_owned()).collect();
            self.guests.extend(found);
            // 途中の誤りで道具が止まると、残りのゲストは走っていない。
            (self.guests.len() > before || said(" が記録と違う")) && !said("native-guest: ")
        } else if job == "trials" {
            // 照合の違いのほかで落ちたもの (作れない、体験版) は読めない。
            self.kikizake |= said("出力か終了コードが記録と違う");
            said("出力か終了コードが記録と違う") && !said("could not compile")
        } else if job == "test" || job.starts_with("test (") {
            let found: Vec<Test> = lines.iter().filter_map(|line| failed_test(line)).collect();
            let all = !found.is_empty() && !said("could not compile") && !said("doctest failed");
            self.tests.extend(found);
            all
        } else {
            false
        }
    }

    /// 足すものが無いか。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tests.is_empty() && self.guests.is_empty() && !self.flux && !self.kikizake
    }

    /// ジョブの間で渡す一行。
    #[must_use]
    pub fn written(&self) -> String {
        let tests = self.tests.iter().map(|test| format!("test {} {}", test.binary, test.name));
        let guests = self.guests.iter().map(|name| format!("guest {name}"));
        tests.chain(guests).chain(self.flux.then(|| "flux".to_owned())).chain(self.kikizake.then(|| "kikizake".to_owned())).collect::<Vec<_>>().join(";")
    }

    /// [`Again::written`] の一行を読む。
    #[must_use]
    pub fn parsed(text: &str) -> Self {
        let mut found = Self::default();
        for entry in text.split(';') {
            match entry.split(' ').collect::<Vec<_>>().as_slice() {
                ["test", binary, name] => {
                    found.tests.insert(Test { binary: (*binary).to_owned(), name: (*name).to_owned() });
                }
                ["guest", name] => {
                    found.guests.insert((*name).to_owned());
                }
                ["flux"] => found.flux = true,
                ["kikizake"] => found.kikizake = true,
                _ => {}
            }
        }
        found
    }

    /// 選んだ試験に、落ちた試験を足す。
    #[must_use]
    pub fn tests_added(&self, chosen: Choice<Picked>) -> Choice<Picked> {
        match chosen {
            Choice::All => Choice::All,
            Choice::Some(mut picked) => {
                picked.known.extend(self.tests.iter().cloned());
                Choice::Some(picked)
            }
        }
    }

    /// 選んだ照合のゲストに、違ったゲストを足す。
    #[must_use]
    pub fn guests_added(&self, chosen: Choice<BTreeSet<String>>) -> Choice<BTreeSet<String>> {
        match chosen {
            Choice::All => Choice::All,
            Choice::Some(mut names) => {
                names.extend(self.guests.iter().cloned());
                Choice::Some(names)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::test;

    #[test]
    fn failed_tests_and_guests_are_read_from_the_logs() {
        let mut again = Again::default();
        let nextest = "2026-12-27T09:59:43Z \u{1b}[31;1m        FAIL\u{1b}[0m [   0.018s] \u{1b}[35;1msake::x64exports\u{1b}[0m \u{1b}[34;1mevery_x\u{1b}[0m\nZ      TIMEOUT [  90.0s] ( 3/10) sake-unit::unit win::menu::draws\n";
        assert!(again.read("test (1)", nextest));
        assert!(again.read("windows", "Z Windows 実機 の flashw が記録と違う\nZ Windows 実機 の childback が記録と違う\n"));
        assert!(again.read("flux", "internal compiler error"));
        assert!(again.read("trials", "Z target/kikizake/opengl/9: 出力か終了コードが記録と違う (0 / 0)\n"));
        assert!(again.kikizake && !Again::default().read("trials", "error: could not compile `sake`\n"));
        assert_eq!(again.tests, BTreeSet::from([test("sake::x64exports every_x"), test("sake win::menu::draws")]));
        assert_eq!(again.guests.iter().map(String::as_str).collect::<Vec<_>>(), ["childback", "flashw"]);
        assert_eq!(Again::parsed(&again.written()), again);
    }

    #[test]
    fn a_run_that_did_not_finish_is_not_passed_over() {
        let mut again = Again::default();
        assert!(!again.read("test (2)", "error: could not compile `sake`\n"));
        assert!(!again.read("test", "Z FAIL [ 1s] a::b c\nerror: doctest failed, to rerun pass `--doc`\n"));
        assert!(!again.read("windows", "Z Windows 実機 の a が記録と違う\nnative-guest: b: 動かせない\n"));
        assert!(!again.read("clippy", "error"));
    }
}

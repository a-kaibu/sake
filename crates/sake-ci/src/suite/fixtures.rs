//! ゲストと実機の記録を変えたときの試験。

use std::collections::{BTreeMap, BTreeSet};

use super::{GUESTS, NODE, Part, Selection, binaries};
use crate::change::Change;
use crate::code::in_name;
use crate::guests;
use crate::map::Test;

mod translated;

/// 翻訳した実行で比べる試験の実行ファイル。
const TRANSLATED: &str = "sake::translated";
/// 翻訳する試験の選び方に効く。ここを変えたら、その試験の実行ファイルを全て走らせる。
const TRANSLATED_POLICY: [&str; 4] = [
    "crates/sake-ci/src/guests.rs",
    "crates/sake-ci/src/suite/fixtures.rs",
    "crates/sake-ci/src/suite/fixtures/translated.rs",
    "crates/sake-ci/src/suite/fixtures/translated/",
];

/// 試験と実機に渡すフォントの一覧。
const FONT_LISTS: [&str; 3] = ["crates/sake-ci/src/fonts.rs", "crates/sake-guestbuild/src/fonts.rs", "crates/sake-testkit/src/fonts.rs"];

impl Selection<'_> {
    pub(super) fn fixtures(&mut self, change: &Change) -> Result<(), String> {
        let known = guests::listed(self.repo)?;
        let changed = guests::changed_using_list(change, self.repo, &known)?;
        if change.touches(&TRANSLATED_POLICY) {
            self.chosen.fresh.insert((TRANSLATED.to_owned(), Part::Whole));
        }
        let translated = translated::names(&changed.own, &known);
        for (name, tests) in self.guests(&changed.own) {
            // 前からあるゲストも、一覧の欄を足すと翻訳した実行の試験が一つ増える。
            if translated.contains(&name) && !tests.iter().any(|test| test.binary == TRANSLATED) {
                self.chosen.fresh.insert((TRANSLATED.to_owned(), Part::Module(name.clone())));
            }
            if let Some(own) = changed.tests.get(&name) {
                // own の名前は guests.rs に無い。試験の表が古くても、一覧の tests (既定はゲストの名前) を使う。
                for (path, _) in self.repo.under("crates/", &format!("/tests/{own}.rs")) {
                    self.chosen.fresh.extend(binaries(self.repo, path).into_iter().map(|binary| (binary, Part::Whole)));
                }
            } else if tests.is_empty() || change.file(&format!("guest/{name}.ja-golden")).is_some_and(|file| file.old.is_none()) {
                // 日本語版の記録を足すと、前からあるゲストにも試験が一つ増える。
                self.chosen.fresh.insert((GUESTS.to_owned(), Part::Module(name)));
            }
            self.chosen.known.extend(tests);
        }
        let through = self.guests(&changed.through).into_values().flatten().collect();
        self.groups.push(through);
        self.recorded(change);
        Ok(())
    }

    /// 試験の表に出ない入力。ビルドで埋め込む実行ファイルや起動時に読む記録は、使う試験のソースから選ぶ。
    fn recorded(&mut self, change: &Change) {
        // 一覧に加え忘れた源や記録には名前から引ける試験が無い。
        if change.touches(&["guest/"]) || change.touches(&guests::TOOLS) {
            self.chosen.fresh.insert(("sake-guestbuild::records".to_owned(), Part::Whole));
        }
        // 試験に渡すフォントを足すと、偽ホストが並べる族が変わる。
        if change.touches(&FONT_LISTS) {
            self.chosen.fresh.insert((GUESTS.to_owned(), Part::Module("listed".to_owned())));
        }
        let linux = change.touches(&["guest/linux/", "crates/sake-testkit/src/linux.rs", "crates/sake-guestbuild/src/linux.rs"]);
        if linux {
            self.chosen.known.extend(self.map.tests().filter(|test| test.binary.starts_with("sake-linux::") || test.binary == "sake-cli::linux").cloned());
            // CLI 本体の単体試験にも PROCESS と XWINDOW がある。
            for module in ["net::tests", "agent::linux"] {
                self.chosen.fresh.insert(("sake-cli::bin/sake".to_owned(), Part::Module(module.to_owned())));
            }
        }
        if change.file("guest/mac/golden/strings.stdout").is_some() {
            self.chosen.fresh.insert(("sake-mac-core".to_owned(), Part::Module("foundation::case".to_owned())));
        }
        let objc = change.touches(&["guest/mac/", "crates/sake-guestbuild/src/mac.rs"]);
        let wide = change.touches(&["guest/x64/"]);
        let mac = change.touches(&["crates/sake-macho/tests/macos/", "crates/sake-testkit/src/mac.rs"]);
        let dynamic = change.touches(&["crates/sake-mac/tests/macos/dynamic"]);
        if !(linux || objc || wide || mac || dynamic) {
            return;
        }
        let reads = |text: &str| {
            linux && text.contains("sake_testkit::linux")
                || wide && text.contains("sake_testkit::x64")
                || objc && (text.contains("guest/mac/") || text.contains("sake_guestbuild::mac::"))
                || mac && text.contains("sake_testkit::mac::")
                || dynamic && text.contains("sake_testkit::mac::dynamic_")
        };
        let users = self.repo.under("crates/", ".rs").filter(|(path, text)| path.contains("/tests/") && reads(text)).flat_map(|(path, _)| binaries(self.repo, path));
        for binary in users {
            // Linux の照合は表で選んだものと重ねない。まだ表に無い実行ファイルは名前で選ぶ。
            if linux && (binary.starts_with("sake-linux::") || binary == "sake-cli::linux") && self.chosen.known.iter().any(|test| test.binary == binary) {
                continue;
            }
            self.chosen.fresh.insert((binary, Part::Whole));
        }
    }

    /// ゲスト -> それを動かす試験。
    fn guests(&mut self, names: &BTreeSet<String>) -> BTreeMap<String, BTreeSet<Test>> {
        let mut found: BTreeMap<String, BTreeSet<Test>> = names.iter().map(|name| (name.clone(), BTreeSet::new())).collect();
        if names.is_empty() {
            return found;
        }
        for (name, tests) in &mut found {
            let word = format!("_{name}_");
            let named = |test: &&Test| test.binary.split_once("::").is_some_and(|(_, file)| file == name) || test.name.split("::").any(|part| format!("_{part}_").contains(&word));
            tests.extend(self.map.tests().filter(named).cloned());
        }
        let by_name = found.clone();
        for (name, binary, function) in self.mentions(|line| guest_words(line, names)) {
            // V8 は計測の表に無い。定数を初期化の共通処理で使うものも、実行ファイルごと選ぶ。
            if binary.split_once("::").is_some_and(|(package, _)| package == NODE) {
                self.chosen.fresh.insert((binary, Part::Whole));
                continue;
            }
            let (tests, exact) = self.there(&binary, function.as_deref());
            // 名前にゲストの名前の付いた試験がある実行ファイルでは、試験でない所 (一覧の定数など) に書いた名前から全てには広げない。
            // ゲストの一覧から作る実行ファイル ([`GUESTS`]) は、試験の名前がゲストの名前を持つ。名前で引けないゲストは足したもので、
            // その試験は [`Self::fixtures`] が名前で走らせる。一覧に名前を書いた行から全てには広げない (PR 1602 は 3276 件を走らせた)。
            let unnamed = binary != GUESTS && !by_name.get(&name).is_some_and(|tests| tests.iter().any(|test| test.binary == binary));
            if (exact || unnamed) && let Some(all) = found.get_mut(&name) {
                all.extend(tests);
            }
        }
        found
    }
}

/// 行 `line` に、文字列 (`"menu"`) か定数 (`MENU`・`MENU_GOLDEN`) で書いた、`names` のゲスト。
pub(super) fn guest_words(line: &str, names: &BTreeSet<String>) -> Vec<String> {
    let mut found = Vec::new();
    let mut before = "";
    for word in line.split_inclusive(|c: char| !in_name(c)) {
        let (name, end) = word.char_indices().next_back().filter(|(_, c)| !in_name(*c)).map_or((word, ""), |(at, _)| word.split_at(at));
        if before == "\"" && end == "\"" && names.contains(name) {
            found.push(name.to_owned());
        } else if !name.is_empty() && !name.contains(|c: char| c.is_ascii_lowercase()) {
            let lower = name.to_ascii_lowercase();
            let short = lower.rsplit_once('_').map(|(guest, _)| guest.to_owned());
            found.extend([Some(lower), short].into_iter().flatten().find(|name| names.contains(name)));
        }
        before = end;
    }
    found
}

#[cfg(test)]
mod tests;

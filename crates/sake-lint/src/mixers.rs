//! ミキサーの能力・線・コントロールは Windows 実機で測った表だけから書く。
//!
//! - winmm/mixer.rs は build/mixer.rs が guest/mixer.golden から作る `mixer_table.rs` を取り込む (手で書いた表を持たない)。
//! - build/mixer.rs は名前の 0 の後ろを Windows が書いていない (ゲストが埋めた 0xCC のまま) ことを確かめる。sake は
//!   そこを書かないので、Windows が書く golden を表にしてはいけない。
//!
//! 範囲の外の値を覚えないこと (set.big) と、閉じても値が残ること (keep.read) は、試験
//! `sake::guests mixer::the_default_host_matches_windows` が Windows 実機の結果と比べて守る (docs/guards.toml)。

use crate::pinned::body;
use crate::{Repo, Report, Rule};

/// ミキサーの実装。
const MIXER: &str = "crates/sake/src/win/winmm/mixer.rs";
/// 表を作る build のモジュール。
const TABLE_BUILD: &str = "crates/sake/build/mixer.rs";
/// ビルドの script。
const BUILD: &str = "crates/sake/build.rs";
/// 測った表を取り込む行。
const TABLE: &str = "include!(concat!(env!(\"OUT_DIR\"), \"/mixer_table.rs\"));";
/// 表を golden から作る行。
const GENERATE: &str = "mixer::generate(&fs::read_to_string(&mixer_golden)?)";
/// golden の在りか。
const GOLDEN: &str = "guest.join(\"mixer.golden\")";
/// 0 の後ろを Windows が書いていれば止める行。
const UNTOUCHED: &str = "return Err(format!(\"{name} の 0 の後ろを Windows が書いている: {line}\"));";

/// ミキサーは測った表から書く。
pub fn mixer_measured(repo: &Repo, report: &mut Report) {
    let mixer = repo.text(MIXER);
    if !mixer.contains(TABLE) {
        report.add(MIXER, 1, "ミキサーの表を guest/mixer.golden から作った mixer_table.rs から取り込んでいない");
    }
    let build = repo.text(BUILD);
    if !build.contains(GOLDEN) || !build.contains(GENERATE) {
        report.add(BUILD, 1, "ミキサーの表を guest/mixer.golden から作っていない");
    }
    if !body(repo.text(TABLE_BUILD), "text").contains(UNTOUCHED) {
        report.add(TABLE_BUILD, 1, "名前の 0 の後ろを Windows が書いていないことを確かめていない (sake はそこを書かない)");
    }
}

/// 自己試験: 表を手で書いたファイルから作る。
pub(crate) fn hand_table(repo: &mut Repo) {
    repo.edit(BUILD, |text| text.replacen(GOLDEN, "guest.join(\"mixer.txt\")", 1));
}

/// 自己試験: Windows が書いた残りも受ける。
pub(crate) fn written_rest(repo: &mut Repo) {
    repo.edit(TABLE_BUILD, |text| text.replacen(UNTOUCHED, "return Ok(value.to_owned());", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mixer-measured",
    kind: crate::Kind::Pin,
    about: "ミキサーの能力・線・コントロールは guest/mixer.golden から作った表だけから書く (名前の 0 の後ろは Windows も書かない)",
    check: mixer_measured,
    breaks: &[hand_table, written_rest],
};

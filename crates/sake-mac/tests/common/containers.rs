//! 中に部品を持つ部品 (組の枠・巻き取る枠・タブ) を、`guest/mac` の実行ファイルで動かす。

use sake_mac::run::Progress;

use crate::screen::{Agent, build};

/// 組の枠と巻き取る枠は、macOS の読み上げと同じく、中の部品の後に題が並ぶ。
#[test]
fn boxes_hold_their_views() {
    let mut agent = Agent::start(&build("boxes", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    let tree = agent.process.scene().to_string();
    let [first, title, second] = ["button \"In box\"", "text \"GroupBox 1\"", "button \"In panel\""].map(|line| tree.find(line).unwrap());
    assert!(first < title && title < second && tree.contains("group"), "{tree}");
    assert_eq!(agent.host.stdout(), b"box made: title [Title]\nbox titled: title [GroupBox 1]\nscroll made: border 0\nscroll lined: border 1\nscroll grooved: border 3\n");
}

/// タブは、見出しの後に選んだ項目の中の部品が並び、見出しを押すと入れ替わる。
#[test]
fn tabs_switch_their_pages() {
    let mut agent = Agent::start(&build("tabs", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    assert_eq!(agent.host.stdout(), b"one: items 1 selected [tabPage1] index 0\nthree: items 3 selected [tabPage1] index 1\nstates 0 1 1\nselected 2: items 3 selected [tabPage2] index 2\nselected 1: items 3 selected [tabPage1] index 1\n");
    let pages = |agent: &Agent| {
        let tree = agent.process.scene().to_string();
        (tree.contains("On page 1"), tree.contains("On page 2"), tree)
    };
    let (first, second, tree) = pages(&agent);
    assert!(first && !second && tree.contains("tabPage3"), "{tree}");
    let heading = "tab \"tabPage2\"";
    let id = agent.process.scene().find(&heading.parse().unwrap()).map(|element| element.id.0).unwrap();
    assert_eq!(agent.process.press(id), Ok(()));
    assert_eq!(agent.wait(), Progress::Waiting);
    let (first, second, tree) = pages(&agent);
    assert!(!first && second, "{tree}");
}

//! 中に部品を持つ部品 (組の枠・巻き取る枠・タブ・選ぶ欄の一覧) を、`guest/mac` の実行ファイルで動かす。

use sake_mac::calls::Refused;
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

/// 選ぶ欄は、押すと一覧の項目が並び、項目を押すと欄の文字がその項目になって一覧が閉じる。
#[test]
fn a_combo_box_offers_its_items() {
    let mut agent = Agent::start(&build("combo", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    let press = |agent: &mut Agent, line: &str| {
        let id = agent.process.scene().find(&line.parse().unwrap()).map(|element| element.id.0).unwrap();
        let pressed = agent.process.press(id);
        assert_eq!(agent.wait(), Progress::Waiting);
        pressed
    };
    assert!(!agent.process.scene().to_string().contains("listitem"));
    assert_eq!(press(&mut agent, "combobox \"\""), Ok(()));
    assert!(agent.process.scene().to_string().contains("listitem \"item3\""));
    assert_eq!(press(&mut agent, "button \"Report\""), Err(Refused::ListOpen));
    assert_eq!(press(&mut agent, "listitem \"item3\""), Ok(()));
    assert!(!agent.process.scene().to_string().contains("listitem"));
    assert_eq!(press(&mut agent, "button \"Report\""), Ok(()));
    let lines = [
        "made: index -1 items 0 value [] object [nil] editable 1 selectable 1",
        "filled: index -1 items 3 value [] object [nil] editable 1 selectable 1",
        "selected 1: index 1 items 3 value [item2] object [item2] editable 1 selectable 1",
        "typed an item: index 1 items 3 value [item3] object [item2] editable 1 selectable 1",
        "typed other: index 1 items 3 value [other] object [item2] editable 1 selectable 1",
        "not editable: index 0 items 3 value [item1] object [item1] editable 0 selectable 0",
        "report: index 2 items 3 value [item3] object [item3] editable 1 selectable 1",
    ];
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()).lines().collect::<Vec<_>>(), lines);
}

/// 画像の欄と層と下の見出しは、macOS の記録と同じ値を返し、木には画像の欄とタブが並ぶ。
#[test]
fn looks_answer_as_recorded() {
    let mut agent = Agent::start(&build("looks", false));
    assert_eq!(agent.wait(), Progress::Waiting);
    let tree = agent.process.scene().to_string();
    assert!(tree.contains("image \"\"") && tree.contains("tab \"Red\""), "{tree}");
    let lines = [
        "image named: 0",
        "picture made: image 0 style 0",
        "picture set: image 0 style 2",
        "page: wants 0 layer 0",
        "page layered: wants 1 layer 1",
        "colours: red 1 yellow 1 same 1",
        "background: 1",
        "tabs: position 1 type 0",
        "tabs at the bottom: position 2 type 1",
        "page shown: wants 1 layer 1 background 1",
    ];
    assert_eq!(String::from_utf8_lossy(agent.host.stdout()).lines().collect::<Vec<_>>(), lines);
}

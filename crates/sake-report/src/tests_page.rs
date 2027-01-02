//! レポート (HTML)・要約・型紙・AI 向けの要約の試験。

use std::collections::BTreeSet;

use sake_meter::event::{Gauge, Gauges, InputKind, Mark, Missing, Returned, Timed};
use sake_meter::jit::Tier;
use sake_meter::profile::{BlockRow, Profile};

use crate::flame::fill;
use crate::page::{html, timeline_json};
use crate::summary::{measures, module_of, modules, summary};
use crate::tests::row;

fn timed(at_ns: u64, mark: Mark) -> Timed {
    Timed { wall_ns: at_ns.saturating_mul(2), at_ns, mark }
}

/// 全ての節に中身がある記録 (名前には HTML と script を壊そうとする文を混ぜる)。
fn rich() -> Profile {
    let evil = "</script><b>@DATA@";
    Profile {
        rows: vec![
            row(&["[段] 実行", "[ゲスト] game.exe+0x10"], 500, 60),
            row(&["[段] 実行", "[ゲスト] game.exe+0x10", "[ゲスト] msvcrt.dll!memcpy"], 300, 40),
            row(&["[段] サービス", "[ゲスト] game.exe+0x10", "[API] kernel32!Sleep"], 1000, 0),
            row(&["[段] 実行", "[ゲスト] 0x00500000"], 10, 5),
            row(&["[参照実行] 冷たい入口", "[ゲスト] 頁 game.exe+0x1000"], 70, 7),
        ],
        blocks: vec![BlockRow { entry: 0x40_1000, tier: Tier::Optimized, calls: 4, steps: 80, exits: [1, 3, 0, 0, 0, 0], place: "game.exe+0x1000".to_owned() }],
        stats: vec![("jit.compiled".to_owned(), 9)],
        missing: vec![Missing { module: "user32.dll".to_owned(), symbol: evil.to_owned(), called: false }, Missing { module: "gdi32.dll".to_owned(), symbol: "GetPixel".to_owned(), called: true }],
        timeline: vec![
            timed(0, Mark::Gauges(Gauges::default().with(Gauge::Handles, 3))),
            timed(10, Mark::Input(InputKind::ButtonDown)),
            timed(16, Mark::Frame { window: 1, width: 640, height: 480 }),
            timed(32, Mark::Frame { window: 1, width: 640, height: 480 }),
            timed(40, Mark::SoundStarved { stream: 2 }),
            timed(50, Mark::Call { api: "kernel32!Sleep".to_owned(), caller: "game.exe+0x10".to_owned(), args: vec![16], returned: Returned::Value { eax: 0, last_error: Some(5) } }),
            timed(60, Mark::Gauges(Gauges::default().with(Gauge::Handles, 7))),
            timed(70, Mark::Stop { eip: 0x40_2000, reason: format!("import が無い {evil}"), stack: vec!["game.exe+0x10".to_owned(), evil.to_owned()] }),
        ],
        ..Profile::default()
    }
}

#[test]
fn the_report_holds_every_section_and_no_raw_markup() {
    let profile = rich();
    let page = html(&profile, "題 <x>");
    for id in ["overview", "stop", "missing", "timeline", "phases", "apis", "calls", "modules", "functions", "blocks", "stats", "flame"] {
        assert!(page.contains(&format!("id=\"{id}\"")), "節 {id}");
        assert!(page.contains(&format!("href=\"#{id}\"")), "目次 {id}");
    }
    assert!(page.contains("<title>題 &lt;x&gt;</title>"));
    // 名前の中の印と終わりのタグは置き換えず、逃がす。
    assert!(!page.contains("</script><b>"), "名前が script を閉じてしまう");
    assert_eq!(page.matches("const DATA = {").count(), 1);
    for marker in ["@TITLE@", "@BODY@"] {
        assert!(!page.contains(marker), "{marker}");
    }
    for text in ["kernel32!Sleep", "GetPixel", "呼ばれて止めた", "game.exe+0x1000", "jit.compiled", "0x00401000", "(1 回)", "0.00 ms", "[参照実行] 冷たい入口", "game.exe", "(イメージの外)", "+4", "0x10"] {
        assert!(page.contains(text), "{text}");
    }
    // 呼ばれて止めた import が先。
    let missing = &page[page.find("id=\"missing\"").unwrap()..];
    assert!(missing.find("GetPixel").unwrap() < missing.find("&lt;/script&gt;&lt;b&gt;@DATA@").unwrap());
    let json = timeline_json(&profile);
    assert!(json.starts_with("{\"frames\":[[16,32],[32,64]],\"inputs\":[[10,"), "{json}");
    assert!(json.contains("\"starved\":[[40,") && json.contains("\"gauges\":[[0,3,"), "{json}");
    assert!(!json.contains('<'));
    // 何も無い記録でも全ての節を書く。
    let empty = html(&Profile::default(), "空");
    assert!(empty.contains("id=\"blocks\"") && empty.contains("無し"));
}

#[test]
fn the_summary_names_every_measure_once() {
    let profile = rich();
    let all = measures(&profile);
    let names: BTreeSet<&String> = all.iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), all.len(), "名前が重なる");
    let value = |name: &str| all.iter().find(|(key, _)| key == name).map(|(_, value)| *value);
    for (name, wanted) in [
        ("frames", 2),
        ("frame_gap.max", 16),
        ("input_to_frame.p50", 6),
        ("sound.starved", 1),
        ("peak.handles", 7),
        ("growth.handles", 4),
        ("missing.count", 2),
        ("missing.called", 1),
        ("calls.captured", 1),
        ("blocks.count", 1),
        ("stat.jit.compiled", 9),
        ("steps.total", 112),
    ] {
        assert_eq!(value(name), Some(wanted), "{name}");
    }
    let text = summary(&profile);
    assert!(text.starts_with("end import が無い "), "{text}");
    assert_eq!(text.lines().count(), all.len().saturating_add(1));
    // 記録が違っても stat. 以外の名前と順は同じ。
    let plain: Vec<String> = measures(&Profile::default()).into_iter().map(|(name, _)| name).collect();
    let rich: Vec<String> = all.into_iter().map(|(name, _)| name).filter(|name| !name.starts_with("stat.")).collect();
    assert_eq!(plain, rich);
    assert!(summary(&Profile::default()).starts_with("end 記録に無い\n"));
}

#[test]
fn guest_time_is_summed_per_module() {
    for (line, module) in [
        ("[ゲスト] game.exe+0x10", "game.exe"),
        ("[ゲスト] 頁 game.exe+0x1000", "game.exe"),
        ("[ゲスト] msvcrt.dll!memcpy", "msvcrt.dll"),
        ("[ゲスト] ?(game.exe+0x20 から間接)", "game.exe"),
        ("[ゲスト] 0x00500000", "(イメージの外)"),
    ] {
        assert_eq!(module_of(line).as_deref(), Some(module), "{line}");
    }
    assert_eq!(module_of("[API] kernel32!Sleep"), None);
    // API の下の行は数えず、参照実行の行はそのイメージに数える。
    assert_eq!(modules(&rich()), vec![("game.exe".to_owned(), 67, 570), ("msvcrt.dll".to_owned(), 40, 300), ("(イメージの外)".to_owned(), 5, 10)]);
}

#[test]
fn filling_a_template_leaves_marks_inside_values_alone() {
    assert_eq!(fill("a@X@b@Y@c@X@", &[("@X@", "<@Y@>"), ("@Y@", "1")]), "a<@Y@>b1c<@Y@>");
    assert_eq!(fill("mail@example @", &[("@X@", "x")]), "mail@example @");
    assert_eq!(fill("", &[("@X@", "x")]), "");
}

#[test]
fn the_triage_names_the_stop_and_what_to_do_next() {
    use crate::triage::{Json, triage};
    let text = triage(&rich(), 8);
    assert!(text.ends_with("}\n") && text.lines().count() == 1, "{text}");
    // 止まった所と呼び出し元、止めた import が先頭近くに、名前の中の markup は逃がして。
    assert!(text.starts_with("{\"end\":\"import が無い "), "{text}");
    assert!(text.contains("\"stop\":{\"eip\":\"0x402000\"") && text.contains("\"stack\":[\"game.exe+0x10\","), "{text}");
    assert!(text.contains("\"missing\":{\"count\":2,\"called\":[\"gdi32.dll!GetPixel\"],\"by_module\":{\"gdi32.dll\":[\"GetPixel\"],\"user32.dll\":["), "{text}");
    // 参照実行の理由・段・API・イメージ・ブロック (返った理由は 0 でないものだけ)・数。
    for part in [
        "\"fallbacks\":[{\"name\":\"冷たい入口\"",
        "\"apis\":[{\"name\":\"kernel32!Sleep\"",
        "\"modules\":[{\"name\":\"game.exe\",\"steps\":67",
        "\"blocks\":[{\"at\":\"game.exe+0x1000\",\"tier\":\"o\",\"calls\":4,\"steps\":80,\"exits\":{\"budget\":1,\"next\":3}}]",
        "\"stats\":{\"jit.compiled\":9}",
        "\"user32.dll\":[\"</script><b>@DATA@\"]",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(text.contains("\"experience\":{\"frames\":2,") && text.contains("\"growth\":{\"handles\":4}"), "{text}");
    // 空の欄は書かない。
    assert!(!text.contains("\"notes\"") && !text.contains(":0,") && !text.contains(":0}") && !text.contains("[]") && !text.contains("{}"), "{text}");
    assert_eq!(triage(&Profile::default(), 8), "{\"end\":\"記録に無い\"}\n");
    // 木の書き方: 入れ子と逃がし。
    let mut out = String::new();
    Json::object(vec![("a", Json::List(vec![Json::Number(1), Json::Text("\"x\"".to_owned())])), ("b", Json::Object(Vec::new()))]).write(&mut out);
    assert_eq!(out, "{\"a\":[1,\"\\\"x\\\"\"],\"b\":{}}");
    let mut out = String::new();
    Json::Text("a\\b\nc".to_owned()).write(&mut out);
    assert_eq!(out, "\"a\\\\b\\u000ac\"");
    assert!(Json::Number(0).is_empty() && !Json::Text(String::new()).is_empty() && Json::List(Vec::new()).is_empty());
}

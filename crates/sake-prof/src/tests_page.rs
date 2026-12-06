//! レポート (HTML)・要約・型紙・体験版の目録の試験。

use std::collections::BTreeSet;
use std::io::Cursor;

use proptest::prelude::*;
use sake_meter::event::{Gauge, Gauges, InputKind, Mark, Missing, Returned, Timed};
use sake_meter::jit::Tier;
use sake_meter::profile::{BlockRow, Profile};

use crate::flame::fill;
use crate::mirror::{Archive, Entry, find, index, line, read_index, write_index};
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
    assert_eq!(value("frames"), Some(2));
    assert_eq!(value("frame_gap.max"), Some(16));
    assert_eq!(value("input_to_frame.p50"), Some(6));
    assert_eq!(value("sound.starved"), Some(1));
    assert_eq!(value("peak.handles"), Some(7));
    assert_eq!(value("growth.handles"), Some(4));
    assert_eq!(value("missing.count"), Some(2));
    assert_eq!(value("missing.called"), Some(1));
    assert_eq!(value("calls.captured"), Some(1));
    assert_eq!(value("blocks.count"), Some(1));
    assert_eq!(value("stat.jit.compiled"), Some(9));
    assert_eq!(value("steps.total"), Some(112));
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
    assert_eq!(module_of("[ゲスト] game.exe+0x10").as_deref(), Some("game.exe"));
    assert_eq!(module_of("[ゲスト] 頁 game.exe+0x1000").as_deref(), Some("game.exe"));
    assert_eq!(module_of("[ゲスト] msvcrt.dll!memcpy").as_deref(), Some("msvcrt.dll"));
    assert_eq!(module_of("[ゲスト] ?(game.exe+0x20 から間接)").as_deref(), Some("game.exe"));
    assert_eq!(module_of("[ゲスト] 0x00500000").as_deref(), Some("(イメージの外)"));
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

const MANIFEST: &str = r#"{"schema_version":1,"generated_at":"t","manufacturers":[{"id":"m1","name":"ブランド\n一"},{"id":"m2","name":"Two"}],
"products":[{"id":"p1","manufacturer_id":"m1","title":"作品 \"A\" \u00e9\ud83c\udf38"},{"id":"p2","manufacturer_id":"m9","title":"B"}],
"files":[
 {"id":"f1","product_id":"p1","kind":"trial","filename":"a_trial.zip","size":1048576,"sha256":"aa11","download_url":"https://h/aa11","sources":[{"x":[1,2.5e3,true,null]}]},
 {"id":"f1b","product_id":"p2","kind":"trial","filename":"again.zip","size":1048576,"sha256":"aa11","download_url":"https://h/aa11"},
 {"id":"f2","product_id":"p2","kind":"movie","filename":"b.mp4","size":5,"sha256":"bb22","download_url":"https://h/bb22"},
 {"id":"f3","product_id":"p2","kind":"patch","filename":"b.exe","size":7,"sha256":"cc33","download_url":null},
 {"id":"f4","product_id":"px","kind":"full","filename":"c.LZH","size":null,"sha256":"dd44deadbeef","download_url":"https://h/dd44"}
],"pages":[]}"#;

#[test]
fn the_manifest_is_indexed_with_titles_and_makers() {
    let entries = index(Cursor::new(MANIFEST)).unwrap();
    assert_eq!(
        entries,
        vec![
            Entry { sha256: "aa11".to_owned(), size: 1_048_576, kind: "trial".to_owned(), filename: "a_trial.zip".to_owned(), title: "作品 \"A\" é🌸".to_owned(), maker: "ブランド\n一".to_owned(), url: "https://h/aa11".to_owned() },
            Entry { sha256: "dd44deadbeef".to_owned(), size: 0, kind: "full".to_owned(), filename: "c.LZH".to_owned(), title: String::new(), maker: String::new(), url: "https://h/dd44".to_owned() },
        ]
    );
    // 壊れた目録は位置と理由を返す。
    for (broken, why) in [
        (MANIFEST.replace("\"schema_version\":1", "\"schema_version\":2"), "schema_version が 1 でない"),
        (MANIFEST.get(..300).unwrap().to_owned(), "途切れた"),
        (MANIFEST.replace("\\ud83c\\udf38", "\\ud83c"), "対にならない代理"),
        (MANIFEST.replace("\"size\":7", "\"size\":nope"), "知らない値"),
        (MANIFEST.replace("\"size\":1048576", "\"size\":-1"), "大きさ -1"),
        (MANIFEST.replace("\"t\",", "\"t\" "), "物の中に"),
        (MANIFEST.replace("\\n", "\\q"), "知らない逃がし"),
    ] {
        let error = index(Cursor::new(broken));
        assert!(error.as_ref().is_err_and(|error| error.contains(why)), "{why}: {error:?}");
    }
}

#[test]
fn archives_are_chosen_by_extension() {
    for (name, archive) in [("a.zip", Archive::Zip), ("A.ZIP", Archive::Zip), ("a.lzh", Archive::SevenZip), ("a.rar", Archive::SevenZip), ("a.exe", Archive::SevenZip), ("a.001", Archive::SevenZip), ("a.7z", Archive::SevenZip), ("a.xp3", Archive::Plain), ("noext", Archive::Plain), ("a.", Archive::Plain)] {
        assert_eq!(Archive::of(name), archive, "{name}");
    }
}

#[test]
fn entries_are_found_by_name_or_hash() {
    let entries = index(Cursor::new(MANIFEST)).unwrap();
    assert_eq!(find(&entries, "dd44deadbe").len(), 1);
    assert_eq!(find(&entries, "ブランド").len(), 1);
    assert_eq!(find(&entries, "C.lzh").len(), 1);
    assert_eq!(find(&entries, "a").len(), 1);
    assert_eq!(find(&entries, "  ").len(), 0);
    assert_eq!(find(&entries, "ffffffff").len(), 0);
    let shown = line(entries.first().unwrap());
    assert!(shown.contains("aa11") && shown.contains("1.0 MiB") && shown.contains("trial") && shown.contains("a_trial.zip"), "{shown}");
}

fn text() -> impl Strategy<Value = String> {
    proptest::string::string_regex("[a-z\t\n あ]{0,8}").unwrap()
}

proptest! {
    /// どんな行も、索引に書いて読むと同じ行に戻る (欄の中のタブと改行は空白、前後の空白は落とす)。
    #[test]
    fn the_index_is_read_back_as_written(rows in proptest::collection::vec((text(), any::<u64>(), text(), text(), text(), text(), text()), 0..8)) {
        let entries: Vec<Entry> = rows.into_iter().map(|(sha256, size, kind, filename, title, maker, url)| Entry { sha256, size, kind, filename, title, maker, url }).collect();
        let tidy = |text: &str| text.replace(['\t', '\n', '\r'], " ").trim().to_owned();
        let expected: Vec<Entry> = entries.iter().map(|entry| Entry { sha256: tidy(&entry.sha256), size: entry.size, kind: tidy(&entry.kind), filename: tidy(&entry.filename), title: tidy(&entry.title), maker: tidy(&entry.maker), url: tidy(&entry.url) }).collect();
        prop_assert_eq!(read_index(&write_index(&entries)).unwrap(), expected);
    }
}

#[test]
fn a_broken_index_is_refused_with_its_line() {
    assert!(read_index("other\n").unwrap_err().contains("見出し"));
    assert!(read_index("sake-mirror 1\na\tb\n").unwrap_err().contains("2 行目: 欄が 7 つでない"));
    assert!(read_index("sake-mirror 1\na\tx\tc\td\te\tf\tg\n").unwrap_err().contains("大きさ x"));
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
    assert!(text.contains("\"user32.dll\":[\"</script><b>@DATA@\"]"), "{text}");
    // 参照実行の理由・段・API・イメージ・ブロック (返った理由は 0 でないものだけ)・数。
    assert!(text.contains("\"fallbacks\":[{\"name\":\"冷たい入口\""), "{text}");
    assert!(text.contains("\"apis\":[{\"name\":\"kernel32!Sleep\""), "{text}");
    assert!(text.contains("\"modules\":[{\"name\":\"game.exe\",\"steps\":67"), "{text}");
    assert!(text.contains("\"blocks\":[{\"at\":\"game.exe+0x1000\",\"tier\":\"o\",\"calls\":4,\"steps\":80,\"exits\":{\"budget\":1,\"next\":3}}]"), "{text}");
    assert!(text.contains("\"stats\":{\"jit.compiled\":9}"), "{text}");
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

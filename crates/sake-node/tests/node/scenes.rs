//! 場面の台本。

use std::path::Path;
use std::process::Command;
use crate::common::{repository, run_args, wasm};
use sake_drive::scenes::Scenes;
use sake::run::{CodePage, Options, Reference, Screen};
use sake_windows::run_program;
use sake_host_native::NativeHost;
use crate::tools::*;

/// `--bench` は標準出力の `BENCH-WAIT` の行に答えて (640, 600) をクリックし、クリックを待つゲストが進み、
/// `BENCH-END` の行の後で駆動が止めて成功で終わる (翻訳したブロックと参照実行器で同じ)。
#[test]
fn the_node_bench_driver_clicks_through_a_wait() {
    let dir = guests("benchclick");
    for reference in [false, true] {
        let ran = run_args(&dir, "benchclick.exe", reference, &["--bench"]);
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            "window=0x00000001\r\nBENCH-WAIT 1 click\ndown x=0x00000280 y=0x00000258\r\nup x=0x00000280 y=0x00000258\r\nbenchclick: done\r\nBENCH-END\n"
        );
        assert_eq!(ran.code, Some(0));
    }
}

/// 場面の台本 `program` で `dir` の `exe` を node/stage.mjs に動かさせた、終了コードと標準エラー。報告は `dir` の report.txt。
fn stage(dir: &Path, exe: &str, codepage: &str, program: &str) -> (Option<i32>, String) {
    let script = dir.join("program.txt");
    std::fs::write(&script, program).unwrap();
    let output = Command::new("node")
        .arg(repository().join("node/stage.mjs"))
        .arg(wasm())
        .arg(dir.join(exe))
        .arg(repository().join("target/fonts"))
        .arg(&script)
        .args([codepage, "1024x768"])
        .arg(dir.join("report.txt"))
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

/// 同じものをネイティブのホストの仮想の時計と参照実行器で動かした報告。
fn native_report(dir: &Path, exe: &str, program: &str) -> String {
    let mut files = sake_host_native::read_program(&dir.join(exe)).unwrap();
    files.fonts = sake_host_native::read_fonts(&repository().join("target/fonts")).unwrap();
    let mut host = NativeHost::new(dir.to_path_buf()).with_virtual_clock().with_scenes(Scenes::read(program).unwrap());
    let options = Options { step_limit: u64::MAX, code_page: CodePage::Western, screen: Screen::Xga, ..Options::default() };
    let outcome = files.with(|program| run_program(&mut host, &mut Reference, program, options)).unwrap();
    host.scenes().unwrap().report(outcome.end.stopped(), outcome.steps)
}

/// 場面の台本は、V8 の翻訳と JavaScript のホストでも、ネイティブのホストと同じ仮想の時刻に同じ画面へ着き、同じ命令の数で終わる。
/// 隣の DLL と機械のフォントも同じものを使う。
#[test]
fn a_scene_program_on_node_reports_the_same_as_the_native_host() {
    let dir = guests("stage");
    for (name, bytes) in [("dll.exe", sake_testkit::DLL), ("dllbase.dll", sake_testkit::DLLBASE), ("dllmod.dll", sake_testkit::DLLMOD), ("textoutg.exe", sake_testkit::GUESTS.iter().find(|guest| guest.name == "textoutg").unwrap().exe)] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let screen = |name: &str, size: &str, within: u64| format!("{name} {size} 20 {within} {}", "20".repeat(2304));
    // 着くのを待たずにクリックする台本。ゲストが進んで台本が終わる。
    let click = "same 0 0 0\nwait 100\ndo click 640 600\nwait 50\n".to_owned();
    // クリックで描き変わった画面にもう一度着く台本と、着けない台本 (画面の違いの大きさが報告に出る)。
    let twice = format!("same 255 768 9999999\narrive {}\ndo click 30 30\nwait 200\narrive {}\n", screen("first", "160x120", 3000), screen("second", "160x120", 500));
    let strict = format!("same 0 0 0\nuntil {} 100 click 30 30\n", screen("never", "160x120", 900));
    let idle = "same 0 0 0\nwait 600000\n".to_owned();
    for (exe, program, ends) in [
        ("benchclick.exe", &click, "done\nstopped "),
        ("gui.exe", &twice, "\ndone\nstopped "),
        ("gui.exe", &strict, "late arrive never 違う升 "),
        ("dll.exe", &idle, "waiting wait\nexited\n"),
        ("textoutg.exe", &idle, "waiting wait\nexited\n"),
    ] {
        assert_eq!(stage(&dir, exe, "1252", program), (Some(0), String::new()), "{exe}");
        let report = std::fs::read_to_string(dir.join("report.txt")).unwrap();
        assert_eq!(report, native_report(&dir, exe, program), "{exe}");
        assert!(report.contains(ends), "{exe}: {report}");
    }
}

/// 台本・コードページ・画面の大きさのどれかが使えなければ、理由を書いて失敗し、報告を書かない。
#[test]
fn a_scene_program_that_is_not_one_is_refused_on_node() {
    let dir = guests("stage-refused");
    assert!(!dir.join("report.txt").exists());
    for (codepage, program, why) in [("1252", "arrive", "Error: "), ("437", "same 0 0 0\nwait 1\n", "コードページ 437")] {
        let (code, stderr) = stage(&dir, "headless.exe", codepage, program);
        assert_eq!(code, Some(1), "{stderr}");
        assert!(stderr.contains(why), "{stderr}");
        assert!(!dir.join("report.txt").exists());
    }
}

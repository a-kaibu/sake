//! 縦断シナリオが Windows 実機と同じ。

use crate::common::{WESTERN, number, run_args};
use sake_testkit::{HEADLESS_EXIT, HEADLESS_GOLDEN, WINDOW_EXIT, WINDOW_GOLDEN, GDI_EXIT, GDI_GOLDEN, INPUT_EXIT, INPUT_GOLDEN, GUI_EXIT, GUI_GOLDEN};
use crate::tools::*;

#[test]
fn the_node_host_matches_windows_with_v8_compiled_blocks() {
    let dir = guests("headless");
    let translated = run(&dir, "headless.exe", false);
    let reference = run(&dir, "headless.exe", true);
    let exit = i32::try_from(HEADLESS_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
    assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
    // 命令は、翻訳する前の冷たい入口 (TargetProfile::translate_after) を参照実行器が、残りの全てを
    // V8 の上の翻訳したコードが実行した。冷たい所はわずか (1% 未満)。
    let (steps, compiled, interpreted) =
        (number(&translated.metrics, "steps"), number(&translated.metrics, "compiled"), number(&translated.metrics, "interpreted"));
    assert_eq!(compiled + interpreted, steps);
    assert!(interpreted > 0 && interpreted * 100 < steps, "参照実行器が {interpreted} / {steps} 命令");
    assert!(number(&translated.metrics, "translated") > 0);
    // 読み込んだ module はどれも、読み込みの中で一度 (TF を立てて) 呼び、V8 の遅延コンパイルを済ませた。
    assert_eq!(number(&translated.metrics, "first_calls"), number(&translated.metrics, "translated"));
}

#[test]
fn the_window_scenario_on_node_matches_windows() {
    let dir = guests("window");
    let translated = run(&dir, "window.exe", false);
    let reference = run(&dir, "window.exe", true);
    let exit = i32::try_from(WINDOW_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(WINDOW_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

#[test]
fn the_gdi_scenario_on_node_matches_windows() {
    let dir = guests("gdi");
    let translated = run(&dir, "gdi.exe", false);
    let reference = run(&dir, "gdi.exe", true);
    let exit = i32::try_from(GDI_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(GDI_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

#[test]
fn the_input_scenario_on_node_matches_windows() {
    let dir = guests("input");
    let translated = run_args(&dir, "input.exe", false, &WESTERN);
    let reference = run_args(&dir, "input.exe", true, &WESTERN);
    let exit = i32::try_from(INPUT_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(INPUT_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

/// Node のホストで、GUI のシナリオ (描画・入力・音) が Windows 実機と同じ。音の装置の無い
/// 設定 (--speakers none) は、音の行の他は同じ。
#[test]
fn the_gui_scenario_on_node_matches_windows() {
    let dir = guests("gui");
    let translated = run_args(&dir, "gui.exe", false, &WESTERN);
    let reference = run_args(&dir, "gui.exe", true, &WESTERN);
    let quiet = run_args(&dir, "gui.exe", false, &["--speakers", "none", "--codepage", "1252"]);
    let sound = |line: &&str| line.starts_with("sound.") || line.contains("msg=0x000003b");
    let quiet = String::from_utf8_lossy(&quiet.stdout).into_owned();
    let golden = String::from_utf8_lossy(GUI_GOLDEN).into_owned();
    assert_eq!(quiet.lines().filter(|line| !sound(line)).collect::<Vec<_>>(), golden.lines().filter(|line| !sound(line)).collect::<Vec<_>>());
    let exit = i32::try_from(GUI_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(GUI_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

/// Node のホストでも、音声のシナリオが Windows 実機と同じ。
#[test]
fn the_audio_scenario_on_node_matches_windows() {
    let dir = guests("audio");
    let translated = run(&dir, "audio.exe", false);
    let reference = run(&dir, "audio.exe", true);
    let exit = i32::try_from(sake_testkit::AUDIO_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::AUDIO_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

/// Node のホストでも、DirectDraw のシナリオが Windows 実機と同じ。
#[test]
fn the_ddraw_scenario_on_node_matches_windows() {
    let dir = guests("ddraw");
    let translated = run(&dir, "ddraw.exe", false);
    let reference = run(&dir, "ddraw.exe", true);
    let exit = i32::try_from(sake_testkit::DDRAW_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::DDRAW_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

/// Node のホストでも、計算のシナリオが Windows 実機と同じ。
#[test]
fn the_compute_scenario_on_node_matches_windows() {
    let dir = guests("compute");
    let translated = run(&dir, "compute.exe", false);
    let reference = run(&dir, "compute.exe", true);
    let exit = i32::try_from(sake_testkit::COMPUTE_EXIT).unwrap();
    assert_eq!((translated.code, reference.code), (Some(exit), Some(exit)));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::COMPUTE_GOLDEN));
    assert_eq!(translated.stdout, reference.stdout);
}

/// Node のホストの壁時計 (JavaScript の Date と getTimezoneOffset) でも、時計のシナリオが Windows 実機と同じ。
#[test]
fn the_clock_scenario_on_node_matches_windows() {
    let dir = guests("clock");
    let translated = run(&dir, "clock.exe", false);
    let exit = i32::try_from(sake_testkit::CLOCK_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::CLOCK_GOLDEN));
}

/// Node のホストの記憶域 (node:fs) でファイルの長さを変える (SetEndOfFile) 答えも Windows 実機と同じ。
#[test]
fn the_setend_scenario_on_node_matches_windows() {
    let dir = guests("setend");
    let translated = run(&dir, "setend.exe", false);
    let exit = i32::try_from(sake_testkit::SETEND_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::SETEND_GOLDEN));
}

/// Node のホストの記憶域 (node:fs) でディレクトリを作る・消す、ファイルを消す答えも Windows 実機と同じ。
#[test]
fn the_folders_scenario_on_node_matches_windows() {
    let dir = guests("folders");
    let translated = run(&dir, "folders.exe", false);
    let exit = i32::try_from(sake_testkit::FOLDERS_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::FOLDERS_GOLDEN));
    assert!(!dir.join("fold_a").exists() && !dir.join("fold_b").exists(), "作ったディレクトリは消えている");
}

/// Node のホストの記憶域 (node:fs) でファイルを移す・写す MoveFileA・MoveFileExA・CopyFileA の答えも Windows 実機と同じ。
#[test]
fn the_movecopy_scenario_on_node_matches_windows() {
    let dir = guests("movecopy");
    let translated = run(&dir, "movecopy.exe", false);
    let exit = i32::try_from(sake_testkit::MOVECOPY_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::MOVECOPY_GOLDEN));
    assert!(!dir.join("e.dir").exists() && !dir.join("b.tmp").exists(), "作ったものは消えている");
}

/// Node のホストの記憶域 (node:fs) でハードリンクを足し、数え、名前の間で移す答えも Windows 実機と同じ。
#[test]
fn the_hardlink_scenario_on_node_matches_windows() {
    let dir = guests("hardlink");
    let translated = run(&dir, "hardlink.exe", false);
    let exit = i32::try_from(sake_testkit::HARDLINK_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::HARDLINK_GOLDEN));
}

/// Node のホストの記憶域 (node:fs) でディレクトリの中を並べる FindFirstFileA・FindNextFileA も Windows 実機と同じ。
#[test]
fn the_findfile_scenario_on_node_matches_windows() {
    let dir = guests("findfile");
    let translated = run(&dir, "findfile.exe", false);
    let exit = i32::try_from(sake_testkit::FINDFILE_EXIT).unwrap();
    assert_eq!(translated.code, Some(exit));
    assert_eq!(String::from_utf8_lossy(&translated.stdout), String::from_utf8_lossy(sake_testkit::FINDFILE_GOLDEN));
}

/// Node のホストも名前を Windows 実機の大文字の表で照合する (実ホストの fold_name と同じ表を sake_fold_unit で
/// 使う): 932 の「ａｂ.txt」で、置いてある「ＡＢ.txt」を開ける。JavaScript の toLowerCase では同じになる
/// Kelvin 記号 (U+212A) と k は Windows では別の名前なので、「k.txt」だけを置いて Kelvin 記号の名前は開けない
/// (guest/namecase.golden)。
#[test]
fn node_names_are_matched_with_the_measured_upper_table() {
    use sake_testkit::synth::{Arg, Call, program};
    let dir = guests("fold");
    std::fs::write(dir.join("ＡＢ.txt"), b"wide").unwrap();
    std::fs::write(dir.join("k.txt"), b"k").unwrap();
    let open = |name: u32| Call::kernel32("CreateFileW", &[Arg::Data(name), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
    let wide = |text: &str| text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    for (name, code) in [("C:\\ａｂ.txt", 0), ("C:\\\u{212A}.txt", 2)] {
        let calls = [Call::kernel32("SetLastError", &[Arg::Value(5)]), open(0), Call::kernel32("GetLastError", &[])];
        std::fs::write(dir.join("fold.exe"), program(&calls, &wide(name))).unwrap();
        for reference in [false, true] {
            assert_eq!(run(&dir, "fold.exe", reference).code, Some(code), "{name} reference={reference}");
        }
    }
}

#[test]
fn exiting_during_a_read_on_node_gives_the_same_run() {
    let dir = guests("exit-during-read");
    let translated = run(&dir, "exit_during_read.exe", false);
    let reference = run(&dir, "exit_during_read.exe", true);
    assert_eq!(translated.code, reference.code);
    assert_eq!(translated.stdout, reference.stdout);
    assert_eq!(number(&translated.metrics, "steps"), number(&reference.metrics, "steps"));
}

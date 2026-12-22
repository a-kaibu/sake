//! 縦断シナリオ: golden のある全てのゲスト (guest/guests.toml の `golden = true`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが Windows 実機
//! (guest/<名前>.golden と guest/<名前>.stderr) と同じで、資源が残らない。
//! ゲストごとの試験は guest/guests.toml から作る (ゲストを足すときにこのファイルは変えない)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

/// 一覧の `index` 番目のゲストを `behavior` のホストで、CI の Windows 実機と同じ実行ファイルの名前と機械のフォント
/// (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) で動かす。
#[cfg(test)]
fn matches_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.get(index).ok_or("一覧に無いゲスト")?;
    let golden = guest.golden.ok_or("golden が無い")?;
    let name = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| {
        let program = sake::run::Program::exe(guest.exe).named(name).with_fonts(fonts);
        // Windows 実機 (CI) と同じく、実行ファイルは記憶域の根 (sake の C:\) にある (guest/childproc.c は自分を子として起こす)。
        let beside = [(guest.file, guest.exe)];
        let code_page = if guest.codepage == Some(932) { sake::run::CodePage::Japanese } else { sake::run::CodePage::Western };
        scenario::matches_windows_with_files(program, (golden, code_page), guest.stderr.unwrap_or_default(), guest.exit, behavior, &beside)
    })
}

/// 機械のフォント (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) を渡して `run` を動かす。
#[cfg(test)]
fn with_machine_fonts(run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<(), String>) -> Result<(), String> {
    let files = sake_testkit::machine_fonts()?;
    let fonts: Vec<sake::run::MachineFont<'_>> = files.iter().map(|(name, bytes)| sake::run::MachineFont { name, bytes }).collect();
    run(&fonts)
}

/// 一覧の `name` のゲストを、CI の Windows 実機と同じ実行ファイルの名前と機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版
/// Windows 実機の標準出力 (guest/<名前>.ja-golden) と比べる。
#[cfg(test)]
fn matches_japanese_windows(name: &str) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or("一覧に無いゲスト")?;
    let (_, golden) = sake_testkit::JAPANESE_GOLDENS.iter().find(|(guest, _)| *guest == name).ok_or("ja-golden が無い")?;
    let file = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| scenario::matches_windows(sake::run::Program::exe(guest.exe).named(file).with_fonts(fonts), *golden, guest.exit, sake_host_fake::Behavior::default()))
}

/// 日本語版 Windows 実機の出力のあるゲストは、どれも下の試験のどれかで比べる。
#[test]
fn every_japanese_golden_has_a_test() {
    let tested = ["charlower", "charprev", "charupper", "dlgpitch", "dxfont", "exename", "expandenv", "fontfam", "fontfilew", "fontsa", "fontsubst", "fontw", "loadstr", "lonebyte", "mbcs", "nls", "oemchar", "pathgrid", "sfxrich", "sortkeyja", "stringsort", "stringtail", "uilang"];
    for (name, _) in &sake_testkit::JAPANESE_GOLDENS {
        assert!(tested.contains(name), "{name} の ja-golden を比べる試験が無い");
    }
}

/// `guest/dlgpitch.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dlgpitch_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dlgpitch"), Ok(()));
}

/// `guest/dxfont.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn dxfont_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("dxfont"), Ok(()));
}

/// `guest/stringsort.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stringsort_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stringsort"), Ok(()));
}

/// `guest/lonebyte.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn lonebyte_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("lonebyte"), Ok(()));
}

/// `guest/sfxrich.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn sfxrich_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("sfxrich"), Ok(()));
}

/// `guest/stringtail.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn stringtail_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("stringtail"), Ok(()));
}

/// `guest/fontfam.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontfam_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontfam"), Ok(()));
}

/// `guest/fontsa.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontsa_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontsa"), Ok(()));
}

/// `guest/fontfilew.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn fontfilew_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontfilew"), Ok(()));
}

/// `guest/fontsubst.c` は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn fontsubst_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontsubst"), Ok(()));
}

/// `guest/fontw.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn fontw_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("fontw"), Ok(()));
}

/// `guest/charlower.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charlower_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charlower"), Ok(()));
}

/// `guest/charprev.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charprev_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charprev"), Ok(()));
}

/// `guest/pathgrid.c` (shlwapi のパスの関数の A の格子) は日本語版 Windows 実機 (932、808 の PC) と同じ。
#[test]
fn pathgrid_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("pathgrid"), Ok(()));
}

/// `guest/charupper.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn charupper_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("charupper"), Ok(()));
}

/// `guest/exename.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn exename_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("exename"), Ok(()));
}

/// `guest/expandenv.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn expandenv_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("expandenv"), Ok(()));
}

/// `guest/loadstr.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn loadstr_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("loadstr"), Ok(()));
}

/// `guest/mbcs.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn mbcs_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("mbcs"), Ok(()));
}

/// `guest/nls.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn nls_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("nls"), Ok(()));
}

/// `guest/oemchar.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn oemchar_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("oemchar"), Ok(()));
}

/// `guest/sortkeyja.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn sortkeyja_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("sortkeyja"), Ok(()));
}

/// `guest/uilang.c` は日本語版 Windows 実機 (932) と同じ。
#[test]
fn uilang_matches_japanese_windows() {
    assert_eq!(matches_japanese_windows("uilang"), Ok(()));
}

/// 振る舞いの性質試験がかつて落とした (縮めた) ホストの振る舞いと、そのときのゲスト (名前が `guest` で始まるゲスト)。
#[cfg(test)]
struct Regression {
    guest: &'static str,
    latency: u64,
    timing: Timing,
    cancel: CancelPolicy,
    duplicate: bool,
    step_cost: u64,
    utc: u64,
    bias: i32,
}

#[cfg(test)]
use sake_host_fake::{CancelPolicy, Timing};

/// かつて落ちた振る舞い (それぞれのゲストの試験の proptest-regressions から写した)。
#[cfg(test)]
const REGRESSIONS: [Regression; 17] = [
    Regression { guest: "capture", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 980, utc: 119_014_471_550_000_000, bias: 555 },
    Regression { guest: "devbitmap", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 481, utc: 137_631_895_040_000_000, bias: -750 },
    Regression { guest: "devcaps", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 134_394_349_750_000_000, bias: -480 },
    Regression { guest: "fontselect", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 2, utc: 133_520_187_700_000_000, bias: 150 },
    Regression { guest: "insertmenu", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 132_117_315_690_000_000, bias: -390 },
    Regression { guest: "menustate", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 150, utc: 120_549_140_500_000_000, bias: -465 },
    Regression { guest: "monitors", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 210, utc: 129_095_282_420_000_000, bias: -615 },
    Regression { guest: "namedmutex", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 3, utc: 120_765_553_050_000_000, bias: -825 },
    Regression { guest: "oncedraw", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 646, utc: 137_480_397_180_000_000, bias: 60 },
    Regression { guest: "onceinput", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 14, utc: 137_542_338_900_000_000, bias: 525 },
    Regression { guest: "oncemisc", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 7, utc: 122_628_930_380_000_000, bias: 375 },
    Regression { guest: "oncesetitem", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 1, utc: 122_560_904_840_000_000, bias: -810 },
    Regression { guest: "sdlwindow", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 222, utc: 122_931_428_690_000_000, bias: 510 },
    Regression { guest: "seh", latency: 28860, timing: Timing::Unannounced, cancel: CancelPolicy::Honor, duplicate: true, step_cost: 1997, utc: 119_027_870_630_000_000, bias: -165 },
    Regression { guest: "showframed", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Ignore, duplicate: false, step_cost: 30, utc: 134_035_073_820_000_000, bias: 45 },
    Regression { guest: "track", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 3, utc: 135_137_448_270_000_000, bias: 75 },
    Regression { guest: "wintext", latency: 0, timing: Timing::Announced, cancel: CancelPolicy::Honor, duplicate: false, step_cost: 0, utc: 136_438_678_440_000_000, bias: -255 },
];

/// かつて落ちた振る舞いでも、そのゲストは Windows 実機と同じ。
#[test]
fn earlier_failing_behaviors_match_windows() {
    for regression in &REGRESSIONS {
        let behavior = sake_host_fake::Behavior {
            latency: kome::Duration::from_nanos(regression.latency),
            timing: regression.timing,
            chunk: None,
            fail: None,
            cancel: regression.cancel,
            duplicate: regression.duplicate,
            step_cost: kome::Duration::from_nanos(regression.step_cost),
            halt_after: None,
            wall: sake::host::WallClock { utc: regression.utc, bias: regression.bias },
        };
        let mut matched = 0;
        for (index, guest) in sake_testkit::GUESTS.iter().enumerate() {
            if guest.golden.is_some() && guest.name.starts_with(regression.guest) {
                assert_eq!(matches_windows(index, behavior), Ok(()), "{}", guest.name);
                matched += 1;
            }
        }
        assert!(matched > 0, "{} という golden のゲストが無い", regression.guest);
    }
}

/// ゲストごとの試験のモジュール。振る舞いの性質試験は、guest/guests.toml の behaviors の通りに作る。
#[cfg(test)]
macro_rules! scenarios {
    ($($name:ident $index:literal $behaviors:ident)*) => {
        $(scenarios!(@guest $name $index $behaviors);)*
    };
    (@guest $name:ident $index:literal any) => { scenarios!(@property $name $index |behavior| behavior); };
    (@guest $name:ident $index:literal paced) => {
        scenarios!(@property $name $index |behavior| sake_host_fake::Behavior { step_cost: sake_host_fake::Behavior::default().step_cost, ..behavior });
    };
    (@property $name:ident $index:literal |$given:ident| $used:expr) => {
        mod $name {
            use proptest::prelude::*;

            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::matches_windows($index, sake_host_fake::Behavior::default()), Ok(()));
            }

            proptest! {
                #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

                /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
                #[test]
                fn any_working_host_matches_windows($given in super::behaviors::behaviors()) {
                    prop_assert_eq!(super::matches_windows($index, $used), Ok(()));
                }
            }
        }
    };
    (@guest $name:ident $index:literal none) => {
        mod $name {
            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::matches_windows($index, sake_host_fake::Behavior::default()), Ok(()));
            }
        }
    };
}

#[cfg(test)]
sake_testkit::each_golden_guest!(scenarios);

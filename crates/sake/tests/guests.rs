//! 縦断シナリオ: golden のある全てのゲスト (guest/guests.toml の `golden = true`)。
//! 偽のホストの様々な振る舞いの下で、標準出力・標準エラー・終了コードが Windows 実機
//! (guest/<名前>.golden と guest/<名前>.stderr) と同じで、資源が残らない。
//! guest/<名前>.ja-golden (日本語版 Windows 実機の出力) のある全てのゲストは、機械のフォントと 932 でも動かして比べる。
//! ゲストごとの試験は guest/guests.toml から作る (ゲストを足すときにこのファイルは変えない)。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/apart.rs"]
mod apart;
#[cfg(test)]
#[path = "common/japanese.rs"]
mod japanese;
#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;
#[cfg(test)]
#[path = "common/listed.rs"]
mod listed;
#[cfg(test)]
#[path = "common/regressions.rs"]
mod regressions;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
use self::listed::{matches_windows, steps_matching_windows};
#[cfg(test)]
use self::regressions::REGRESSIONS;

/// かつて落ちた振る舞いでも、そのゲストは Windows 実機と同じ。
#[test]
fn earlier_failing_behaviors_match_windows() {
    for regression in &REGRESSIONS {
        let behavior = regression.behavior();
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

/// ホストが機械のフォントを渡していないときは、内部の障害でなく、測っていない形として止まる
/// (fuzz_targets/pe.rs が linkdraw の実行ファイルから見つけた)。
#[test]
fn linkdraw_without_the_linked_font_is_refused_by_name() {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "linkdraw").unwrap();
    let mut host = sake_host_fake::FakeHost::new(sake_host_fake::Behavior::default());
    let outcome = sake_windows::run(&mut host, guest.exe, sake::run::Options::default());
    let case = sake_gdi32::cases::Gdi32Case::LinkedFontGlyph.into();
    assert_eq!(outcome.end, sake::end::End::Unsupported(sake::end::Unsupported::Api { api: "DrawTextW", case }));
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
            #[test]
            fn the_default_host_matches_windows() {
                assert_eq!(super::listed::short_enough(super::steps_matching_windows($index, sake_host_fake::Behavior::default())), Ok(()));
            }

            /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
            #[test]
            fn any_working_host_matches_windows() {
                super::listed::any_working_host_matches_windows($index, |$given| $used);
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

/// ja-golden のあるゲストごとの試験のモジュール。比べ方は [`japanese`] の関数の名前。
#[cfg(test)]
macro_rules! japanese {
    ($($name:ident $index:literal $compared:ident)*) => {
        mod japan {
            $(mod $name {
                #[test]
                fn the_japanese_host_matches_windows() {
                    assert_eq!(crate::japanese::$compared($index), Ok(()));
                }
            })*
        }
    };
}

#[cfg(test)]
sake_testkit::each_japanese_guest!(japanese);

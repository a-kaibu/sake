//! build.rs が Windows 実機の golden から表を作る前の確かめ (crates/sake/build/)。
//! 表の根拠にならない golden (ミキサーの名前の 0 の後ろを Windows が書いた、ビットマップを選んだメモリ DC の
//! GetDeviceCaps が画面の DC と違う) はビルドを失敗させる。

#[cfg(test)]
#[path = "../build/emit.rs"]
pub mod emit;

#[cfg(test)]
#[path = "../build/oem.rs"]
pub mod oem;

#[cfg(test)]
#[path = "../build/menu.rs"]
pub mod menu;

#[cfg(test)]
#[path = "../build/cp932.rs"]
pub mod cp932;

#[cfg(test)]
#[path = "../build/mixer.rs"]
pub mod mixer;

#[cfg(test)]
#[path = "../build/firstcalls.rs"]
pub mod firstcalls;

#[cfg(test)]
#[path = "../build/indexed.rs"]
pub mod indexed;

#[cfg(test)]
mod tables {
    /// Windows 実機のミキサーの golden。
    const MIXER: &str = include_str!("../../../guest/mixer.golden");
    /// Windows 実機の GetDeviceCaps の golden。
    const DEVCAPS: &str = include_str!("../../../guest/devcaps.golden");
    /// Windows 実機の、ビットマップを選んだメモリ DC の GetDeviceCaps の golden。
    const DIBCAPS: &str = include_str!("../../../guest/dibcaps.golden");

    /// 932 の全ての文字のメニューの項目の幅 (日本語版 Windows 実機)。
    const MENU_CHARS: &str = include_str!("../../../guest/menuchars.ja-golden");

    const MENU_PAIRS: &str = include_str!("../../../guest/menupairs.ja-golden");
    const MENU_KANJI: &str = include_str!("../../../guest/menukanji.txt");

    /// `chars`・`pairs`・`kanji` を 932 の文字の幅・組・漢字の組の出力として、メニューの書体の表を作る。
    fn menu_table(chars: &str, pairs: &str, kanji: &str) -> Result<String, String> {
        let sources = super::menu::Sources {
            western: include_str!("../../../guest/menu.golden"),
            japanese: include_str!("../../../guest/menu.ja-golden"),
            japanese_chars: chars,
            western_pairs: include_str!("../../../guest/menupairs.golden"),
            japanese_pairs: pairs,
            kanji,
            rc: include_str!("../../../guest/menu.rc"),
        };
        super::menu::generate(&sources, &super::cp932::decoded(include_str!("../../../guest/cp932.golden"))?)
    }

    /// 測ったメニューの文字の幅からは表を作り、行の欠けた出力・二度測って違う幅・形の違う項目・余白の違う項目・計れなかった組・
    /// 漢字の組の字詰めは拒む。
    #[test]
    fn the_menu_table_refuses_missing_or_conflicting_widths() {
        assert!(menu_table(MENU_CHARS, MENU_PAIRS, MENU_KANJI).is_ok());
        let cases = [
            (0, "row.97 40-7e:0c", "row.97 41-7e:0c", "0x9740 の幅が無い"),
            (0, "single 20-21:03", "single 20-21:04", "の幅が測るたびに違う"),
            (0, "menuchars: end", "odd.8140 item=0x0000001b", "一文字の項目の形が他と違う"),
            (0, "text.tab item=0x0000001d", "text.tab item=0x0000001e", "項目の大きさが guest/menu.ja-golden と違う"),
            (1, "ascii 20:03", "ascii 20:04", "の幅が測るたびに違う"),
            (1, "ascii 20:03 ", "ascii ", "94 文字しか無い"),
            (1, "pair.41 59:-1", "pair.41 59:-2", "の字詰めが測るたびに違う"),
            (1, "menupairs: end", "", "途中で終わっている"),
            (1, "kanji=", "measured.wrong=", "計れなかった項目がある"),
            (2, "menukanji: end", "", "途中で終わっている"),
            (2, "kanji=", "kanji.all=", "漢字の組に字詰めがある"),
        ];
        for (at, measured, broken, reason) in cases {
            let mut sources = [MENU_CHARS, MENU_PAIRS, MENU_KANJI].map(str::to_owned);
            let changed = sources[at].replacen(measured, broken, 1);
            assert_ne!(changed, sources[at], "{measured}");
            sources[at] = changed;
            let refused = menu_table(&sources[0], &sources[1], &sources[2]);
            assert!(refused.as_ref().is_err_and(|error| error.contains(reason)), "{broken}: {:?}", refused.err());
        }
    }

    /// 測ったミキサーからは表を作り、名前の 0 の後ろを Windows が書いた golden (sake はそこを書かない) は拒む。
    #[test]
    fn the_mixer_table_refuses_names_windows_wrote_past_the_nul() {
        assert!(super::mixer::generate(MIXER).is_ok());
        let written = MIXER.replacen("short=\"Volume\" rest=0x000000ccx0x00000009", "short=\"Volume\" rest=0x00000000x0x00000009", 1);
        assert_ne!(written, MIXER);
        let refused = super::mixer::generate(&written);
        assert!(refused.as_ref().is_err_and(|error| error.contains("0 の後ろを Windows が書いている")), "{refused:?}");
    }

    /// 測った GetDeviceCaps からは表を作り、ビットマップを選んだメモリ DC が画面の DC と違う golden は拒む。
    #[test]
    fn the_device_caps_table_refuses_selected_bitmaps_that_differ() {
        assert!(super::indexed::device_caps(DEVCAPS, DIBCAPS).is_ok());
        let differs = format!("{DIBCAPS}differs.dib8 index=0x00000000\n");
        let refused = super::indexed::device_caps(DEVCAPS, &differs);
        assert!(refused.as_ref().is_err_and(|error| error.contains("画面の DC と違う番号")), "{refused:?}");
        let missing = DIBCAPS.replacen("dib16: scanned", "", 1);
        assert!(super::indexed::device_caps(DEVCAPS, &missing).is_err());
    }
}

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

    /// `japanese_chars` を 932 の文字の幅の出力として、メニューの書体の表を作る。
    fn menu_table(japanese_chars: &str) -> Result<String, String> {
        let sources = super::menu::Sources {
            western: include_str!("../../../guest/menu.golden"),
            japanese: include_str!("../../../guest/menu.ja-golden"),
            japanese_chars,
            rc: include_str!("../../../guest/menu.rc"),
        };
        super::menu::generate(&sources, &super::cp932::decoded(include_str!("../../../guest/cp932.golden"))?)
    }

    /// 測ったメニューの文字の幅からは表を作り、行の欠けた出力・二度測って違う幅・形の違う項目・余白の違う項目は拒む。
    #[test]
    fn the_menu_table_refuses_missing_or_conflicting_widths() {
        assert!(menu_table(MENU_CHARS).is_ok());
        let cases = [
            ("row.97 40-7e:0c", "row.97 41-7e:0c", "0x9740 の幅が無い"),
            ("single 20-21:03", "single 20-21:04", "の幅が測るたびに違う"),
            ("menuchars: end", "odd.8140 item=0x0000001b", "一文字の項目の形が他と違う"),
            ("text.tab item=0x0000001d", "text.tab item=0x0000001e", "項目の大きさが guest/menu.ja-golden と違う"),
        ];
        for (measured, broken, reason) in cases {
            let golden = MENU_CHARS.replacen(measured, broken, 1);
            assert_ne!(golden, MENU_CHARS, "{measured}");
            let refused = menu_table(&golden);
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

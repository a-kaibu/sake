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

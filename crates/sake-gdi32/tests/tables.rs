//! build.rs が Windows 実機の golden から表を作る前の確かめ (crates/sake-gdi32/build/)。
//! 表の根拠にならない golden (ビットマップを選んだメモリ DC の GetDeviceCaps が画面の
//! DC と違うなど) はビルドを失敗させる。

#[cfg(test)]
#[path = "../build/indexed.rs"]
pub mod indexed;

#[cfg(test)]
mod tables {
    /// Windows 実機の GetDeviceCaps の golden。
    const DEVCAPS: &str = include_str!("../../../guest/devcaps.golden");
    /// Windows 実機の、ビットマップを選んだメモリ DC の GetDeviceCaps の golden。
    const DIBCAPS: &str = include_str!("../../../guest/dibcaps.golden");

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

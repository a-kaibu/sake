//! 動的な読み込みの試験。

/// SetDefaultDllDirectories が受け付けるのは探す所の旗の組だけで、実行ファイルと同じ所は APPLICATION_DIR か DEFAULT_DIRS が足す。
#[test]
fn the_default_directories_accept_only_search_flags() {
    for flags in 0..=0x3FFF_u32 {
        let accepted = flags != 0 && flags & !0x3E00 == 0;
        assert_eq!(crate::dynamic::leaves_out_the_exe_dir(flags), accepted.then_some(flags & 0x1200 == 0), "{flags:#x}");
    }
    assert_eq!(crate::dynamic::leaves_out_the_exe_dir(u32::MAX), None);
}


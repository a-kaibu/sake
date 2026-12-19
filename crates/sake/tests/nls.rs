//! 縦断シナリオ: 地域の情報 (`guest/nls.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/nls.golden`、1252 の設定で動かす) と同じ。既定の設定 (932) では既定の
//! 地域は日本語 (日本)。

#[cfg(test)]
#[path = "common/defaults.rs"]
mod defaults;

#[cfg(test)]
mod nls {
    use sake_testkit::{NLS, NLS_EXIT};

    /// 既定の設定では、既定の地域は日本語 (日本) で、ANSI のコードページは 932。
    #[test]
    fn the_default_code_page_is_japanese() {
        assert_eq!(super::defaults::default_settings_print(NLS, NLS_EXIT, &["user.ansicp.w=0x00000004 error=0x000004d2 data=39333200cccccccccccccccc", "system.iso639.w=0x00000003 error=0x000004d2 data=6a6100cccccccccccccccccc"]), Ok(()));
    }
}

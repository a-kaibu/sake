//! 既定の設定 (932) の既定の地域は日本語 (日本) (`guest/nls.c`)。Windows 実機の出力とは guests.rs が比べる。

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

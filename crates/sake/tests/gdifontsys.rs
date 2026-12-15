//! システムのフォント (ＭＳ ゴシック) の計測 (guest/gdifontsys.c)。
//!
//! - 縦断シナリオ: 偽のホストに実機のフォントのファイル (C:\Windows\Fonts\msgothic.ttc) を備え、
//!   ゲストの出力が Windows 実機 (`guest/gdifontsys.golden`) と同じ。
//! - 実機のフォントのファイルが無い画面では試験できないので、読めなければ何も確かめずに終わる。

#[cfg(test)]
mod gdifontsys {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIFONTSYS, GDIFONTSYS_EXIT, GDIFONTSYS_GOLDEN};

    #[test]
    fn the_gdifontsys_scenario_matches_windows() {
        let Ok(font) = std::fs::read("C:/Windows/Fonts/msgothic.ttc") else {
            return;
        };
        let Ok(raster) = std::fs::read("C:/Windows/Fonts/jvgasys.fon") else {
            return;
        };
        let mut host = FakeHost::new(Behavior::default());
        host.add_system_font("msgothic.ttc", &font);
        host.add_system_font("jvgasys.fon", &raster);
        let outcome = run(&mut host, GDIFONTSYS, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIFONTSYS_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIFONTSYS_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

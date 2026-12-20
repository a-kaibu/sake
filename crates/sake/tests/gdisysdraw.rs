//! 既定の System フォント (jvgasys.fon) のテキスト描画 (guest/gdisysdraw.c)。
//!
//! - 縦断シナリオ: 偽のホストに実機のフォントのファイル (C:\Windows\Fonts\jvgasys.fon) を備え、
//!   ゲストの出力が Windows 実機 (`guest/gdisysdraw.golden`) と同じ。
//! - 実機のフォントのファイルが無い画面では試験できないので、読めなければ何も確かめずに終わる。

#[cfg(test)]
mod gdisysdraw {
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDISYSDRAW, GDISYSDRAW_EXIT, GDISYSDRAW_GOLDEN};

    #[test]
    fn the_gdisysdraw_scenario_matches_windows() {
        let Ok(font) = std::fs::read("C:/Windows/Fonts/jvgasys.fon") else {
            return;
        };
        let mut host = FakeHost::new(Behavior::default());
        host.add_system_font("jvgasys.fon", &font);
        let outcome = run(&mut host, GDISYSDRAW, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDISYSDRAW_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDISYSDRAW_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

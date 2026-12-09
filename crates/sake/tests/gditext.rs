//! GDI のテキストの計測まわり (guest/gditext.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gditext.golden`) と同じ。

#[cfg(test)]
mod gditext {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDITEXT, GDITEXT_EXIT, GDITEXT_GOLDEN};

    #[test]
    fn the_gditext_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDITEXT, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDITEXT_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDITEXT_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

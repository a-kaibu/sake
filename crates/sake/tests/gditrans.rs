//! GDI のTransparentBlt (guest/gditrans.c)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gditrans.golden`) と同じ。

#[cfg(test)]
mod gditrans {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDITRANS, GDITRANS_EXIT, GDITRANS_GOLDEN};

    #[test]
    fn the_gditrans_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDITRANS, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDITRANS_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDITRANS_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

//! GDI の RoundRect (guest/gdiround.c)。

#[cfg(test)]
mod gdiround {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{GDIROUND, GDIROUND_EXIT, GDIROUND_GOLDEN};

    #[test]
    fn the_gdiround_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDIROUND, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDIROUND_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDIROUND_GOLDEN));
        assert!(host.stderr().is_empty());
    }
}

//! 全ての文字の代わりの書体の表 (guest/dwfallmap.c と `sake_dwrite::mapchars`) と、両端揃えの広がり方の表 (guest/dwjustset.c と
//! `sake_dwrite::layout::justify`) と、機械に置かない書体の持つ文字の表 (guest/dwcover.c)。
//!
//! ゲストは 111 万の文字を九つの地域で調べるので、sake では終わりまで動かさない。Windows 実機の出力 (`guest/dwfallmap.golden`) は表の元に
//! する。ここでは、上限まで動かす間の答えがどれも成功で、出力が実機と食い違わないことを確かめる。

#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

#[cfg(test)]
mod dwfallmap {
    use super::machine_fonts::with_machine_fonts;
    use sake::end::End;
    use sake::run::{CodePage, Options, Program};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{DWCOVER, DWCOVER_GOLDEN, DWFALLMAP, DWFALLMAP_GOLDEN, DWFALLSAME, DWFALLSAME_GOLDEN, DWGDINAME, DWGDINAME_GOLDEN, DWJUSTSET, DWJUSTSET_GOLDEN, GUESTS};
    use sake_windows::Run;

    /// `program` を `limit` 命令まで動かし、出力が実機の出力 `golden` の初めの部分かを確かめて、終わり方を返す。
    fn begins(program: Program<'_>, limit: u64, code_page: CodePage, golden: &[u8]) -> End {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(program, Options { step_limit: limit, code_page, ..Options::default() });
        assert!(!host.stdout().is_empty() && golden.starts_with(host.stdout()));
        outcome.end
    }

    /// `program` を [`begins`] で、日本語版 Windows 実機の書体のある機械で動かし、ゲスト `name` の日本語版の出力と比べる。
    fn matches_japanese_windows(name: &str, program: Program<'_>, limit: u64) -> End {
        let golden = GUESTS.iter().find(|guest| guest.name == name).and_then(|guest| guest.japanese).unwrap();
        with_machine_fonts(|fonts| Ok(begins(program.with_fonts(fonts), limit, CodePage::Japanese, golden.0))).unwrap()
    }

    #[test]
    fn the_first_characters_are_mapped_as_on_windows() {
        assert!(matches!(begins(DWFALLMAP.into(), 3_000_000, CodePage::Western, DWFALLMAP_GOLDEN), End::StepLimit));
    }

    #[test]
    fn the_first_characters_are_mapped_as_on_japanese_windows() {
        assert!(matches!(matches_japanese_windows("dwfallmap", DWFALLMAP.into(), 3_000_000), End::StepLimit));
    }

    #[test]
    fn the_same_tables_are_compared_as_on_windows() {
        assert!(matches!(begins(DWFALLSAME.into(), 3_000_000, CodePage::Western, DWFALLSAME_GOLDEN), End::StepLimit));
        assert!(matches!(matches_japanese_windows("dwfallsame", DWFALLSAME.into(), 3_000_000), End::StepLimit));
    }

    #[test]
    fn the_first_held_characters_are_listed_as_on_windows() {
        assert!(matches!(begins(DWCOVER.into(), 3_000_000, CodePage::Western, DWCOVER_GOLDEN), End::StepLimit));
    }

    /// 名前を集める GetInformationalStrings は機械に無い書体のファイルで止まるので、その前の、集まりの全ての書体の LOGFONT への変換までを比べる。
    #[test]
    fn every_font_is_converted_to_a_logfont_as_on_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(DWGDINAME, Options { step_limit: 200_000_000, code_page: CodePage::Western, ..Options::default() });
        assert!(DWGDINAME_GOLDEN.starts_with(host.stdout()));
        let shown = host.stdout().split(|&byte| byte == b'\n').filter(|line| line.starts_with(b"font ")).count();
        assert_eq!(shown, DWGDINAME_GOLDEN.split(|&byte| byte == b'\n').filter(|line| line.starts_with(b"font ")).count());
        assert!(matches!(outcome.end, End::Unsupported(_)), "{:?}", outcome.end);
    }

    #[test]
    fn every_font_is_converted_to_a_logfont_as_on_japanese_windows() {
        let golden = GUESTS.iter().find(|guest| guest.name == "dwgdiname").and_then(|guest| guest.japanese).unwrap().0;
        with_machine_fonts(|fonts| {
            let mut host = FakeHost::new(Behavior::default());
            let program = Program::from(DWGDINAME).with_fonts(fonts);
            let outcome = host.run(program, Options { step_limit: 200_000_000, code_page: CodePage::Japanese, ..Options::default() });
            assert!(golden.starts_with(host.stdout()));
            let shown = host.stdout().split(|&byte| byte == b'\n').filter(|line| line.starts_with(b"font ")).count();
            assert_eq!(shown, golden.split(|&byte| byte == b'\n').filter(|line| line.starts_with(b"font ")).count());
            assert!(matches!(outcome.end, End::Unsupported(_)), "{:?}", outcome.end);
            Ok(())
        })
        .unwrap();
    }

    /// 字の位置は描く関数 (Draw) で測っているので、そこまでを比べる。
    #[test]
    fn the_measured_layouts_are_made_as_on_windows() {
        assert!(matches!(begins(DWJUSTSET.into(), 3_000_000, CodePage::Western, DWJUSTSET_GOLDEN), End::Unsupported(_)));
        assert!(matches!(matches_japanese_windows("dwjustset", DWJUSTSET.into(), 3_000_000), End::Unsupported(_)));
    }
}

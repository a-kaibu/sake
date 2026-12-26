//! GDI と DIB の縦断シナリオ (guest/gdi.c): 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdi.golden`) と同じ。画素の規則の
//! 性質試験は sake-gdi32-core の `surface` にある。

#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

#[cfg(test)]
mod gdi {
    use super::machine_fonts::with_machine_fonts;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::Options;
    use sake::win::leaf::{Leaves, Loans};
    use sake_testkit::{GDI, GDI_EXIT, GDI_GOLDEN};
    use sake_windows::Run;

    #[test]
    fn the_gdi_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(GDI, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDI_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDI_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    /// 長さ 0 の成功は、メモリ DC と計測した標準フォントの両方を満たすときだけ。
    #[test]
    fn zero_text_requires_memory_dc_and_measured_stock_font() {
        use sake::end::Unsupported;
        use sake::host::Control;
        use sake::mem::Backings;
        use sake::run::Program;
use sake::win::api::{Call, Dll, Form};
use sake_gdi32::cases::Gdi32Case;
use sake::win::{Env, Reply, Windows};
        use sake_guestmem::region::VecRegion;
        use sake_ordered::BTreeMap;

        let options = Options::default();
        let mut host = FakeHost::new(Behavior::default());
        let (mut kernel, _keeper) = kome::Kernel::new(host.begin(), options.limits).expect("カーネル");
        let mut backings = Backings::new(&mut kernel, options.limits.backing_bytes()).expect("実体");
        let mut region = VecRegion::default();
        let mut outgoing = BTreeMap::new();
        let mut drawn = sake::host::Drawn::default();
        let mut outputs = Vec::new();
        let mut env = Env::new(&mut kernel, &mut backings, &mut region, &mut host, &mut outgoing, &mut drawn, &mut outputs);
        let program = Program::exe(sake_testkit::GDITEXTZERO);
        let image = sake::pe::parse::<u32>(program.exe).expect("試験の PE");
        let mut leaves = sake_windows::All::default();
        leaves.split().1.start(program.fonts, program.font_list, &options).expect("画面");
        let mut windows = Windows::start(&mut env, sake::win::Executable::Flat(Box::new(image)), program, (options, sake_windows::SHELF)).expect("試験のプロセス");
        let thread = env.kernel.ready_thread(0).expect("最初のスレッド");

        let mut call = |dll, name: &str, args: &[u32]| {
            let api = sake_windows::SHELF.find(dll, name).expect("API の行");
            (api.call.0)(&mut Loans::new(&mut leaves), &mut windows, &mut env, &Call { thread, eip: 0, args, name: api.name, form: Form::Stdcall })
        };
        let returned = |result| match result {
            Ok(Reply::Return(value)) => value,
            other => panic!("値を返さなかった: {other:?}"),
        };
        let memory = returned(call(Dll::Gdi32, "CreateCompatibleDC", &[0]));
        let screen = returned(call(Dll::User32, "GetDC", &[0]));
        let system = returned(call(Dll::Gdi32, "GetStockObject", &[13])); // SYSTEM_FONT
        let other = returned(call(Dll::Gdi32, "GetStockObject", &[11])); // ANSI_FIXED_FONT
        assert_ne!(system, other);
        assert_eq!(returned(call(Dll::Gdi32, "GetCurrentObject", &[screen, 6])), system);
        assert_eq!(returned(call(Dll::Gdi32, "SelectObject", &[memory, other])), system);
        assert_eq!(returned(call(Dll::Gdi32, "GetCurrentObject", &[memory, 6])), other);

        // 作ったばかりの DC の既定のビットマップへの描画は、画素を残さずに TRUE (guest/defdraw.golden)。
        assert_eq!(returned(call(Dll::Gdi32, "TextOutA", &[memory, 3, 2, 0, 0])), 1);
        let bitmap = returned(call(Dll::Gdi32, "CreateCompatibleBitmap", &[screen, 4, 4]));
        assert_ne!(returned(call(Dll::Gdi32, "SelectObject", &[memory, bitmap])), 0);

        // 実機の結果は仮定せず、今の Sake が扱わない二つの範囲を確認する。
        let expected = End::Unsupported(Unsupported::Api { api: "TextOutA", case: Gdi32Case::DrawNonMemoryFont.into() });
        let actual = [memory, screen].map(|dc| call(Dll::Gdi32, "TextOutA", &[dc, 3, 2, 0, 0]));
        assert!(actual.iter().all(|result| result.as_ref().err() == Some(&expected)), "{actual:?}");
    }

    /// 機械の書体を深い面で使った跡は、実機と同じに浅い面に残る。仮名を描いた後の跡は実機でも前の使い方で変わるので、
    /// 送り幅は答え、前後の隙間だけを断る。
    #[test]
    fn machine_font_traces_match_windows_until_kana_is_drawn() {
        use sake::end::Unsupported;
        use sake::run::{CodePage, Program};
        use sake_gdi32::cases::Gdi32Case;
        use sake_testkit::{TEXTFADE, TEXTFADE_GOLDEN};
        use sake_windows::Run;

        let mut host = FakeHost::new(Behavior::default());
        let options = Options { code_page: CodePage::Western, ..Options::default() };
        let outcome = with_machine_fonts(|fonts| Ok(host.run(Program::from(TEXTFADE).with_fonts(fonts), options))).unwrap();
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Api { api: "GetCharABCWidthsW", case: Gdi32Case::UnsettledSmoothing.into() }));
        let stdout = host.stdout();
        assert!(stdout.ends_with(b"\r\nt 12289: 16 |"), "{}", String::from_utf8_lossy(stdout));
        assert!(TEXTFADE_GOLDEN.starts_with(stdout));
    }
}

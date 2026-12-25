//! 縦断シナリオ: TranslateAcceleratorA (NScripter のメッセージの繰り返し) (`guest/translateaccel.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/translateaccel.golden`) と同じ。

#[cfg(test)]
mod translateaccel {
    use sake::end::{End, Unsupported};
    use sake_user32::cases::User32Case;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::host::{InputEvent, Scan, Vk};
    use sake::run::{Arguments, CodePage, Options, Program};
    use sake_testkit::TRANSLATEACCEL;
    use sake_windows::Run;

    /// 引数 `mode` の手順で動かした終わりと標準出力。`shift` なら 1 ミリ秒で Shift を押す。
    fn local(mode: &str, shift: bool) -> (End, String) {
        let program = Program::exe(TRANSLATEACCEL).with_arguments(Arguments::new(mode).unwrap());
        let mut host = FakeHost::new(Behavior::default());
        if shift {
            host.add_input(kome::Instant::from_nanos(1_000_000), InputEvent::Key { vk: Vk(0x10), scan: Scan { code: 0x2A, extended: false }, down: true });
        }
        let end = host.run(program, Options { code_page: CodePage::Western, step_limit: 20_000_000, ..Options::default() }).end;
        (end, String::from_utf8_lossy(host.stdout()).into_owned())
    }

    /// 灰色だが選べない印の無い最上段の項目を描くことは測っていないので止まる (並べることは guest/graybar.golden で測った)。
    #[test]
    fn unmeasured_cases_stop() {
        assert_eq!(local("d", false).0, End::Unsupported(Unsupported::Api { api: "DefWindowProcA", case: User32Case::DrawGrayTopItem.into() }));
    }

    /// 入力の列から届いた Shift を押していれば、修飾の無い F5 の行は合わず、答えは 0 で最後のエラーは変わらない
    /// (修飾の全ての組は guest/accelkeys.golden で測った)。
    #[test]
    fn a_key_held_by_input_is_a_modifier() {
        let (end, text) = local("s", true);
        assert_eq!(end, End::Exited { code: 43, exception: None }, "{text}");
        assert_eq!(text.split("shift.f5").nth(1), Some("\r\n  ret=0x00000000 error=0x000004d2\r\n"), "{text}");
    }
}

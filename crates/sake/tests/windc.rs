//! GetWindowDC で枠に描いた画素がホストへ届くこと (guest/windc.c)。標準出力の実機との一致は guests の試験が見る。

#[cfg(test)]
mod windc {
    use sake::end::End;
    use sake::host::{Border, Frame, Shown};
    use sake::run::Options;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::WINDC;
    use sake_windows::Run;

    #[test]
    fn a_drawing_on_the_frame_reaches_the_host() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(WINDC, Options::default());
        assert!(matches!(outcome.end, End::Exited { code: 42, .. }), "{:?}", outcome.end);
        let borders = host.borders();
        let border = borders.last().unwrap();
        // 塗ったのは移した後のウィンドウ (60, 70) の枠。
        assert_eq!((border.left, border.top, border.width, border.height), (60, 70, 320, 200));
        let pixels = border.shown.pixels();
        let at = |x: usize, y: usize| pixels.as_chunks::<4>().0.get(y.saturating_mul(320).saturating_add(x)).copied();
        assert_eq!((at(2, 3), at(5, 6)), (Some([0, 0, 0, 255]), Some([0, 0, 0, 255])));
        // 塗っていない枠と、クライアントの中 (塗った所も) は透ける。
        assert_eq!((at(1, 3), at(6, 3), at(10, 34)), (Some([0; 4]), Some([0; 4]), Some([0; 4])));
        let whole = border.around(host.frames().last().unwrap());
        assert_eq!((whole.left, whole.top, whole.width, whole.height), (60, 70, 320, 200));
    }

    #[test]
    fn a_border_surrounds_its_client() {
        let at = kome::Instant::ZERO;
        let border = Border { window: 2, left: 10, top: 20, width: 3, height: 2, at, shown: Shown::Pixels([[1, 2, 3, 255], [0; 4], [0; 4], [0; 4], [9, 9, 9, 255], [0; 4]].concat()) };
        let client = Frame { window: 2, left: 11, top: 21, width: 1, height: 1, at, shown: Shown::Pixels(vec![4, 5, 6, 0]), shape: None, alpha: 255 };
        let whole = border.around(&client);
        assert_eq!((whole.window, whole.left, whole.top, whole.width, whole.height), (2, 10, 20, 3, 2));
        // 描いた枠は四つ目のバイトを 0 にし、描いていない所は黒、クライアントの所は (枠に画素があっても) クライアントの画素。
        assert_eq!(&*whole.shown.pixels(), [[1, 2, 3, 0], [0; 4], [0; 4], [0; 4], [4, 5, 6, 0], [0; 4]].concat().as_slice());
    }
}

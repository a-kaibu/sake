//! 返さずに持ち続けた DC への描画 (guest/keptdc.c と `sake::win::user32::refresh`)。
//!
//! ゲストは DC を返さないまま三度に分けて描き、Windows 実機では画面の DC から色を読む (`guest/keptdc.golden`)。
//! sake は画面の DC の画素を読めないのでそこで止まる。止まるまでにホストへ見せた最後の画面が、実機の画面の色と同じことを確かめる。

#[cfg(test)]
mod keptdc {
    use sake::end::End;
    use sake::host::Frame;
    use sake::run::Options;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{KEPTDC, KEPTDC_GOLDEN};

    /// 画面の (x, y) の COLORREF (0x00BBGGRR)。
    fn color(frame: &Frame, (x, y): (u32, u32)) -> u32 {
        let at = usize::try_from((y * frame.width + x) * 4).unwrap();
        let [blue, green, red, _] = <[u8; 4]>::try_from(&frame.pixels[at..at + 4]).unwrap();
        u32::from(blue) << 16 | u32::from(green) << 8 | u32::from(red)
    }

    #[test]
    fn a_window_drawn_through_a_kept_dc_reaches_the_host() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(KEPTDC, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        let golden = String::from_utf8_lossy(KEPTDC_GOLDEN).into_owned();
        assert!(matches!(outcome.end, End::Unsupported(_)), "{:?} {stdout}", outcome.end);
        assert!(stdout.ends_with("drawn\r\n") && golden.starts_with(&stdout), "{:?} {stdout}", outcome.end);
        let line = |name: &str| {
            let value = golden.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix("=0x")).unwrap();
            u32::from_str_radix(value, 16).unwrap()
        };
        let frames = host.frames();
        // 三度の描画は間に Sleep があるので、一つずつ別の画面としてホストへ届く。
        assert_eq!(frames.len(), 3);
        for frame in &frames {
            assert_eq!((frame.left, frame.top, frame.width, frame.height), (120, 90, 80, 80));
        }
        let points = [
            ("screen.corner", (1, 1)),
            ("screen.blit.first", (4, 4)),
            ("screen.blit.last", (35, 35)),
            ("screen.between", (37, 37)),
            ("screen.fill.first", (40, 40)),
            ("screen.fill.last", (79, 79)),
        ];
        for (name, at) in points {
            assert_eq!(color(frames.last().unwrap(), at), line(name), "{name}");
        }
    }
}

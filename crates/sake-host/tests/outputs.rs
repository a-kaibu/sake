//! ホストへ渡す出力・入力・時刻の値の性質。

#[cfg(test)]
mod outputs {
    use kome::Instant;
    use proptest::prelude::*;
    use sake_host::ring::Ring;
    use sake_host::virtual_time::VirtualTime;
    use sake_host::{Border, Browser, Clock, Uncounted, Frame, InputEvent, Output, Page, PageView, Pending, Ready, Screen, Shown, Sound, SoundSample, SoundStream, Speaker, WallClock, Work, await_settled, deliver};

    fn at(nanos: u64) -> Instant {
        Instant::from_nanos(nanos)
    }

    /// 受け取った出力と、眠った時刻を覚えるだけのホスト。
    #[derive(Debug, Default)]
    struct Seen {
        outputs: Vec<Output>,
        slept: Vec<Instant>,
    }

    impl Speaker for Seen {
        fn sound(&mut self, sound: Sound) {
            self.outputs.push(Output::Sound(sound));
        }
    }

    impl Screen for Seen {
        fn frame(&mut self, frame: Frame) {
            self.outputs.push(Output::Frame(frame));
        }

        fn border(&mut self, border: Border) {
            self.outputs.push(Output::Border(Box::new(border)));
        }
    }

    impl Browser for Seen {
        fn page(&mut self, page: Page) {
            self.outputs.push(Output::Page(page));
        }
    }

    impl Clock for Seen {
        fn now(&mut self) -> Instant {
            Instant::ZERO
        }

        fn wall(&mut self) -> WallClock {
            WallClock::FIXED
        }

        fn sleep_until(&mut self, at: Instant) {
            self.slept.push(at);
        }

        fn ran(&mut self, _: Work) {}
    }

    /// 一色の画面。
    fn frame((left, top): (i32, i32), (width, height): (u32, u32), color: u8) -> Frame {
        let bytes = usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap();
        Frame { window: 1, left, top, width, height, at: at(5), shown: Shown::Pixels(vec![color; bytes]), shape: None, alpha: 255 }
    }

    fn output() -> impl Strategy<Value = Output> {
        prop_oneof![
            any::<u32>().prop_map(|stream| Output::Sound(Sound::Close { stream: SoundStream(stream) })),
            any::<u8>().prop_map(|color| Output::Frame(frame((0, 0), (2, 1), color))),
            any::<u8>().prop_map(|color| Output::Border(Box::new(Border { window: 1, left: 0, top: 0, width: 1, height: 1, at: at(1), shown: Shown::Pixels(vec![color; 4]) }))),
            any::<u32>().prop_map(|view| Output::Page(Page::Close { view: PageView(view) })),
        ]
    }

    proptest! {
        /// どの出力も、それを受ける口へ一度だけ、渡した順に届く。
        #[test]
        fn every_output_reaches_its_own_door(outputs in prop::collection::vec(output(), 0..8)) {
            let mut seen = Seen::default();
            for output in &outputs {
                deliver(&mut seen, output.clone());
            }
            prop_assert_eq!(seen.outputs, outputs);
        }

        /// 待つ要求が無いときだけ、限りまで眠る。
        #[test]
        fn only_an_idle_wait_sleeps(until in prop::option::of(any::<u64>()), ready in prop_oneof![Just(Ready::Idle), Just(Ready::Pending), any::<u64>().prop_map(|nanos| Ready::At(at(nanos)))]) {
            let mut seen = Seen::default();
            await_settled(&mut seen, ready, until.map(at));
            let want: Vec<Instant> = until.map(at).into_iter().filter(|_| ready == Ready::Idle).collect();
            prop_assert_eq!(seen.slept, want);
        }

        /// 溜めた画素は次の一度だけに載り、上限を超えて戻らない。
        #[test]
        fn drawn_pixels_are_told_once(rounds in prop::collection::vec((prop::collection::vec(any::<u64>(), 0..4), any::<u64>()), 0..6)) {
            let mut drawn = Uncounted::default();
            for (pixels, steps) in rounds {
                for one in &pixels {
                    drawn.drew(*one);
                }
                let sum = pixels.iter().fold(0, |sum: u64, one| sum.saturating_add(*one));
                prop_assert_eq!(drawn.with(steps), Work { steps, pixels: sum });
                prop_assert_eq!(drawn.with(steps), Work::steps(steps));
            }
        }

        /// 仮想の壁時計は、時刻の 100 ナノ秒の数だけ決まった始まりから進む。
        #[test]
        fn the_virtual_wall_follows_the_time(one in any::<u64>(), two in any::<u64>()) {
            let wall = |nanos| VirtualTime::ZERO.slept(at(nanos)).wall();
            prop_assert_eq!(wall(one).utc.saturating_sub(WallClock::FIXED.utc), one / 100);
            prop_assert_eq!(wall(one).bias, WallClock::FIXED.bias);
            prop_assert_eq!(one.max(two) / 100 == one / 100, wall(one.max(two)) == wall(one));
        }

        /// 鳴らすものの無い列は、どの長さでも無音のサンプルになる: 符号無しは中央、他は 0。
        #[test]
        fn an_empty_ring_plays_silence(len in 0usize..64) {
            for (sample, center) in [(SoundSample::Unsigned8, 128), (SoundSample::Signed16, 0), (SoundSample::Float32, 0)] {
                let mut out = vec![1u8; len];
                Ring::new(16, sample.silence()).pull(&mut out);
                prop_assert_eq!(out, vec![center; len]);
            }
        }

        /// 届ける順は時刻の順で、同じ時刻のものは足した順。早すぎれば渡さず、何も変えない。
        #[test]
        fn inputs_come_out_by_time_then_by_arrival(times in prop::collection::vec(0u64..8, 0..24), step in 1u64..4) {
            let mut pending = Pending::default();
            for (index, nanos) in times.iter().enumerate() {
                pending.add(at(*nanos), InputEvent::Move { x: i32::try_from(index).unwrap(), y: 0 });
            }
            let mut want: Vec<(u64, usize)> = times.iter().copied().zip(0..).collect();
            want.sort_unstable();
            let mut want = want.into_iter().peekable();
            let mut now = 0u64;
            while let Some(due) = pending.next_due() {
                prop_assert_eq!(Some(due), want.peek().map(|(nanos, _)| at(*nanos)));
                let before = pending.len();
                if let Some(event) = pending.take(at(now)) {
                    prop_assert!(due <= at(now));
                    let (_, index) = want.next().unwrap();
                    prop_assert_eq!(event, InputEvent::Move { x: i32::try_from(index).unwrap(), y: 0 });
                    prop_assert_eq!(pending.len().saturating_add(1), before);
                } else {
                    prop_assert!(due > at(now));
                    prop_assert_eq!(pending.len(), before);
                    now = now.saturating_add(step);
                }
            }
            prop_assert!(pending.is_empty() && want.next().is_none());
        }

        /// 枠の中に置いた画面: 画素ごとに、クライアントの中はクライアント、外は描いた枠か黒。
        #[test]
        fn a_window_is_its_border_around_its_client(
            (left, top) in (-100i32..100, -100i32..100),
            (across, down) in (-3i32..6, -3i32..6),
            (width, height) in (1u32..6, 1u32..6),
            (inner, tall) in (0u32..6, 0u32..6),
            drawn in prop::collection::vec(any::<bool>(), 25),
        ) {
            let place = |x: u32, y: u32| usize::try_from(y.saturating_mul(width).saturating_add(x)).unwrap();
            let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| if drawn[place(x, y)] { [9, 9, 9, 255] } else { [3, 3, 3, 0] }).collect();
            let border = Border { window: 1, left, top, width, height, at: at(3), shown: Shown::Pixels(pixels) };
            let client = frame((left.saturating_add(across), top.saturating_add(down)), (inner, tall), 7);
            let whole = border.around(&client);
            prop_assert_eq!((whole.left, whole.top, whole.width, whole.height, whole.at), (left, top, width, height, at(5)));
            let whole = whole.shown.pixels().into_owned();
            let within = |along: u32, offset: i32, size: u32| (offset..offset.saturating_add_unsigned(size)).contains(&i32::try_from(along).unwrap());
            for y in 0..height {
                for x in 0..width {
                    let want = if within(x, across, inner) && within(y, down, tall) { [7; 4] } else if drawn[place(x, y)] { [9, 9, 9, 0] } else { [0; 4] };
                    prop_assert_eq!(whole.as_chunks::<4>().0[place(x, y)], want, "{} {}", x, y);
                }
            }
        }
    }
}

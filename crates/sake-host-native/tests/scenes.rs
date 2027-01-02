//! 場面の台本を持ったネイティブのホスト。駆動そのものは sake-drive の試験。

#[cfg(test)]
mod scenes {
    use kome::Instant;
    use sake_host::{Control, Frame, Input, Screen, Shown};
    use sake_host_native::NativeHost;
    use sake_drive::scenes::Scenes;

    fn at(ms: u64) -> Instant {
        Instant::from_nanos(ms.saturating_mul(1_000_000))
    }

    #[test]
    fn the_native_host_plays_a_program_until_it_ends() {
        let dir = sake_harness::Scratch::new("scenes-host").unwrap();
        let host = || NativeHost::new(dir.path().to_path_buf()).with_virtual_clock();
        assert!(host().scenes().is_none());
        let program = format!("same 0 0 0\narrive title 64x48 5 500 {}\n", "09".repeat(2304));
        let mut host = host().with_scenes(Scenes::read(&program).unwrap());
        assert_eq!((host.next_input(), host.input(at(0)), host.next_input(), host.halted()), (Some(at(0)), None, Some(at(500)), false));
        host.frame(Frame { window: 1, left: 0, top: 0, width: 64, height: 48, at: at(3), shown: Shown::Pixels(vec![9; 64 * 48 * 4]), shape: None, alpha: 255 });
        assert_eq!((host.input(at(8)), host.halted()), (None, true));
        assert_eq!(host.scenes().map(|scenes| scenes.arrivals().len()), Some(1));
    }
}

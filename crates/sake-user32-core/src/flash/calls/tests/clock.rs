//! 点滅の時刻の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::portable::FlashInfoIn;
use sake_winapi::step::Operation as _;

use super::{INFO, Owned, thread, view};
use crate::flash::Seen;
use crate::flash::calls::{FlashWindowEx, Flashes};

/// 1 ミリ秒のナノ秒。
const MILLI: u64 = 1_000_000;

/// 止めるまで点滅する旗 (FLASHW_TIMER) と、枠を描く旗 (FLASHW_CAPTION)。
const UNTIL_STOPPED: u32 = 5;

/// 窓 `hwnd` に FlashWindowEx を呼ぶ。
fn ask(flashes: &mut Flashes, windows: &Owned, now: u64, [hwnd, flags, timeout]: [u32; 3]) {
    let mut memory: BTreeMap<u32, u8> = [20, hwnd, flags, 0, timeout].iter().flat_map(|word| word.to_le_bytes()).zip(INFO..).map(|(byte, at)| (at, byte)).collect();
    let started = FlashWindowEx::start(view(flashes, windows, (None, now), &mut memory), (FlashInfoIn::narrow(Va::new(INFO)),));
    assert!(started.is_ok(), "{started:?}");
}

proptest! {
    /// 点滅は、始めた時刻と前の一打ちから間隔だけ後に一度ずつ、早い順に、同じ時刻なら番号の順に来る。間隔の 0 は 530 ミリ秒。
    /// 止めたウィンドウは忘れる。
    #[test]
    fn every_beat_comes_at_its_time(starts in prop::collection::vec((0..4u64, prop_oneof![Just(0u32), 1..6u32]), 1..4), waits in prop::collection::vec(0..4u64, 0..40)) {
        let windows = Owned((1..4u32).map(|hwnd| (Hwnd(hwnd), thread(1))).collect());
        let seen = |_: Hwnd| Seen { active: false, foreground: false };
        let (mut flashes, mut dues, mut now) = (Flashes::default(), BTreeMap::<u32, (u64, u64)>::new(), 0u64);
        for ((wait, timeout), hwnd) in starts.into_iter().zip(1u32..) {
            now = now.saturating_add(wait.saturating_mul(MILLI));
            ask(&mut flashes, &windows, now, [hwnd, UNTIL_STOPPED, timeout]);
            let interval = u64::from(if timeout == 0 { 530 } else { timeout }).saturating_mul(MILLI);
            dues.insert(hwnd, (now.saturating_add(interval), interval));
        }
        for wait in waits {
            let nearest = dues.iter().map(|(hwnd, (due, interval))| (*due, *hwnd, *interval)).min();
            let told = flashes.next(thread(1), &windows).map(|(due, hwnd)| (due.nanos(), hwnd.0));
            prop_assert_eq!(told, nearest.map(|(due, hwnd, _)| (due, hwnd)));
            let beaten = flashes.beat(thread(1), &windows, kome::Instant::from_nanos(now), seen).map(|(hwnd, _)| hwnd.0);
            let due = nearest.filter(|(due, _, _)| *due <= now);
            prop_assert_eq!(beaten, due.map(|(_, hwnd, _)| hwnd));
            if let Some((_, hwnd, interval)) = due {
                dues.insert(hwnd, (now.saturating_add(interval), interval));
            }
            now = now.saturating_add(wait.saturating_mul(MILLI));
        }
        for hwnd in 1..4u32 {
            ask(&mut flashes, &windows, now, [hwnd, 0, 0]);
        }
        prop_assert_eq!(flashes, Flashes::default());
    }
}

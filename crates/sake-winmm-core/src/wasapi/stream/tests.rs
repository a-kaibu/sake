//! 再生の流れの試験。

use kome::Instant;

use super::{Area, Lent, Pace, Returned, Stream};
use crate::wasapi::convert::Quality;
use crate::wasapi::format::{Layout, Sample};
use proptest::prelude::*;

const fn millis(count: u64) -> Instant {
    Instant::from_nanos(count.wrapping_mul(1_000_000))
}

fn filled(frames: u32) -> Stream {
    let mut stream = Stream::new(Layout::mixed(Sample::Float), Area { frames: 4800, base: 0x1000 });
    assert_eq!(stream.borrow(frames), Lent::Whole);
    assert_eq!(stream.finish(frames, true), Returned::Taken(frames));
    stream.append(millis(0), frames, None);
    stream
}

/// 装置は全体の 10 ミリ秒の格子の境ごとに 480 フレームを取り、空になっても動き続け、止めると溜まりが残る。
#[test]
fn the_device_takes_a_period_at_each_grid_line() {
    let mut stream = filled(1000);
    assert_eq!(stream.settle(millis(50)), None);
    assert!(!stream.stop(millis(50)));
    assert!(stream.start(millis(57)) && !stream.start(millis(57)) && stream.is_running());
    assert_eq!(stream.settle(millis(59)), None);
    assert_eq!(stream.settle(millis(60)).map(|bytes| bytes.len()), Some(480 * 4));
    assert_eq!(stream.queued(), 520);
    assert_eq!(stream.settle(millis(99)).map(|bytes| bytes.len()), Some(520 * 4));
    assert_eq!((stream.queued(), stream.settle(millis(500))), (0, None));
    stream.append(millis(500), 700, None);
    assert_eq!(stream.settle(millis(505)), None);
    assert!(stream.stop(millis(505)));
    assert_eq!((stream.settle(millis(900)), stream.queued(), stream.is_running()), (None, 700, false));
    // 装置の位置は鳴っていた周期の数で、Reset で戻らない。再生の位置は戻る。
    assert_eq!(stream.device_position(millis(900)), 45 * 480);
    assert_eq!(stream.position(millis(900)), 1240);
    stream.clear();
    assert_eq!((stream.queued(), stream.position(millis(900)), stream.device_position(millis(900)), stream.rate()), (0, 0, 45 * 480, 48_000));
}

/// 借りた数より少なく返すと、返した分だけが溜まり、貸し借りが終わる。
#[test]
fn a_returned_part_is_queued_and_ends_the_loan() {
    let mut stream = filled(4000);
    assert_eq!(stream.borrow(801), Lent::TooMany);
    assert_eq!(stream.borrow(800), Lent::Whole);
    assert!(stream.is_lent());
    assert_eq!(stream.borrow(1), Lent::Already);
    assert_eq!(stream.finish(801, true), Returned::TooMany);
    assert_eq!(stream.finish(1, true), Returned::Taken(1));
    stream.append(millis(0), 1, Some(&[0, 0, 0, 0x3F, 0, 0, 0, 0xBF]));
    assert!(!stream.is_lent());
    assert_eq!((stream.queued(), stream.finish(1, false)), (4001, Returned::NotLent));
    assert_eq!(stream.queue.iter().rev().take(4).copied().collect::<Vec<u8>>(), [0xC0, 0, 0x40, 0]);
}

/// 変換する流れは、初めに取るときだけフィルタの分を多く取る。
#[test]
fn a_converting_stream_is_primed_once() {
    let mut stream = filled(4000);
    stream.pace = Pace::Converting { rate: 44_100, quality: Quality::Default, periods: 0 };
    assert!(stream.start(millis(5)));
    assert_eq!(stream.settle(millis(10)).map(|bytes| bytes.len()), Some(1356 * 4));
    assert_eq!(stream.settle(millis(20)).map(|bytes| bytes.len()), Some(441 * 4));
}

proptest! {
    /// どんな順の操作でも、溜まりは区画を越えず、溜まりのバイトの数はフレームの数の 4 倍。
    #[test]
    fn the_queue_stays_within_the_buffer(steps in proptest::collection::vec((0_u8..6, 0_u32..6000, 0_u64..100), 0..64)) {
        let mut stream = Stream::new(Layout::mixed(Sample::Sixteen), Area { frames: 4800, base: 0 });
        let mut time = 0_u64;
        for (step, frames, passed) in steps {
            time = time.saturating_add(passed);
            match step {
                0 => {
                    let _ = stream.borrow(frames);
                }
                1 => {
                    if let Returned::Taken(taken) = stream.finish(frames, true) {
                        stream.append(millis(time), taken, None);
                    }
                }
                2 => {
                    let _ = stream.start(millis(time));
                }
                3 => {
                    let _ = stream.stop(millis(time));
                }
                4 => {
                    let before = stream.queued();
                    let taken = stream.settle(millis(time)).map_or(0, |bytes| bytes.len());
                    prop_assert_eq!(taken, host(before.saturating_sub(stream.queued())));
                }
                _ => stream.clear(),
            }
            prop_assert!(stream.queued() <= 4800);
            prop_assert_eq!(stream.device_position(millis(time)) % 480, 0);
            prop_assert_eq!(stream.queue.len(), host(stream.queued()));
        }
    }
}

/// `frames` フレームの溜まりのバイトの数。
fn host(frames: u32) -> usize {
    sake_num::host_len(frames).saturating_mul(4)
}

use proptest::prelude::*;

use super::{Marks, last_shown};
use crate::system::{Payload, Ticks};
use crate::video::Rate;

fn ticks(count: u64) -> Option<Ticks> {
    Ticks::default().after(count)
}

#[test]
fn a_time_belongs_to_the_first_picture_of_its_packet() {
    let mut marks = Marks::default();
    marks.put(0, ticks(10));
    marks.put(100, None);
    marks.put(200, ticks(30));
    marks.put(300, ticks(40));
    marks.put(400, ticks(50));
    assert_eq!(marks.take(20), ticks(10));
    // 同じ組の次の絵と、時刻の無い組の絵。
    assert_eq!((marks.take(90), marks.take(150)), (None, None));
    // 絵の始まらない組の時刻は、次の組の時刻に替わる。
    assert_eq!(marks.take(300), ticks(40));
    // 初めの 350 バイトを捨てると、400 から始まる組は 50 から始まる。
    marks.forget(350);
    assert_eq!((marks.take(49), marks.take(50)), (None, ticks(50)));
    // 捨てた所で始まる組の時刻は、残りの初めの絵の時刻になる。
    marks.put(10, ticks(60));
    marks.forget(20);
    assert_eq!(marks.take(0), ticks(60));
}

/// 種類 `kind` (1 = I、2 = P、3 = B) の絵の頭。
fn picture(kind: u8) -> [u8; 8] {
    [0, 0, 1, 0, 0, kind << 3, 0xff, 0xf8]
}

fn payload(start: Option<Ticks>, kinds: &[u8]) -> Payload {
    Payload { start, data: kinds.iter().flat_map(|kind| picture(*kind)).collect() }
}

#[test]
fn the_last_picture_is_the_last_shown() {
    let rate = Rate { frames: 30, seconds: 1 };
    let last = |payloads: &[Payload]| last_shown(payloads, rate);
    // I0 P3 B1 B2: 最後に見せるのは P3。
    assert_eq!(last(&[payload(ticks(0), &[1]), payload(ticks(9_000), &[2, 3]), payload(ticks(6_000), &[3])]), ticks(9_000));
    // P3 に時刻が無ければ、B2 の一枚分の後。
    assert_eq!(last(&[payload(ticks(0), &[1, 2]), payload(ticks(3_000), &[3, 3])]), ticks(9_000));
    // I だけの、初めの組だけに時刻のある 30 枚 (guest/mpegdec/colours.mpg と同じ並び)。
    assert_eq!(last(&[payload(ticks(45_000), &[1]), payload(None, &[1; 29])]), ticks(132_000));
    // 始めの見えない絵は数えない。
    assert_eq!(last(&[payload(None, &[1, 1]), payload(ticks(7), &[1])]), ticks(7));
    assert_eq!(last(&[payload(None, &[1])]), None);
    assert_eq!(last(&[]), None);
}

proptest! {
    /// 時刻は、時間の単位の数を足したもの。64 ビットに収まらなければ無い。
    #[test]
    fn ticks_add_up(first in any::<u64>(), second in prop_oneof![any::<u64>(), 0..9u64]) {
        let sum = u64::try_from(u128::from(first).saturating_add(second.into())).ok();
        prop_assert_eq!(ticks(first).and_then(|first| first.after(second)).map(Ticks::count), sum);
    }

    /// 最後に見せる絵の時刻は、見せる順に並べた絵の、最後の時刻のある絵から一枚ずつ数えたもの。どこで組に分けても同じ数え方をする。
    #[test]
    fn the_last_time_is_counted_in_the_order_of_showing(kinds in prop::collection::vec(1..=3u8, 0..9), cuts in prop::collection::vec((0..80usize, any::<bool>()), 0..7), frames in 1..61u32, seconds in 1..3u32) {
        let stream: Vec<u8> = kinds.iter().flat_map(|kind| picture(*kind)).collect();
        // 組の始まる位置と時刻。時刻は組ごとに違う。
        let mut starts: Vec<(usize, Option<Ticks>)> = cuts.iter().zip(1..).map(|((at, timed), number)| ((*at).min(stream.len()), if *timed { ticks(1_000_000_u64.saturating_mul(number)) } else { None })).collect();
        starts.push((0, None));
        starts.sort_by_key(|(at, _)| *at);
        let ends = starts.iter().skip(1).map(|(at, _)| *at).chain([stream.len()]);
        let payloads: Vec<Payload> = starts.iter().zip(ends).map(|((from, start), to)| Payload { start: *start, data: stream[*from..to].to_vec() }).collect();
        // 前の絵の頭より後、この絵の頭までに始まる組の時刻のうち、最後のもの。
        let time = |number: usize| {
            let (after, until) = (number.checked_sub(1).map(|before| before.saturating_mul(8)), number.saturating_mul(8));
            starts.iter().filter(|(at, _)| after.is_none_or(|after| *at > after) && *at <= until).filter_map(|(_, start)| *start).next_back()
        };
        // 参照の絵 (I と P) は、次の参照の絵の前までの B の後に見せる。
        let mut shown: Vec<(usize, bool, usize)> = Vec::new();
        for (number, kind) in kinds.iter().enumerate() {
            let group = kinds[..=number].iter().filter(|kind| **kind != 3).count();
            shown.push((group, *kind != 3, number));
        }
        shown.sort_unstable();
        let timed = shown.iter().rposition(|(_, _, number)| time(*number).is_some());
        let expected = timed.map(|at| {
            let since = u64::try_from(shown.len().saturating_sub(1).saturating_sub(at)).unwrap();
            let after = since.saturating_mul(90_000).saturating_mul(seconds.into()).checked_div(frames.into()).unwrap();
            time(shown[at].2).unwrap().count().saturating_add(after)
        });
        prop_assert_eq!(last_shown(&payloads, Rate { frames, seconds }).map(Ticks::count), expected);
    }
}

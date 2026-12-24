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

use super::*;
use sake_image::Shrink;

mod progressive;

const BIG: &[u8] = include_bytes!("../../../../sake-image/src/file/jpeg/consume/data/big.jpg");

/// `stream` の写しを、`at` を流れの位置として読みに答えながら終わりまで進める。呼び出しと最後の答えを返す。
fn run(stream: &mut Stream, at: &mut usize, data: &[u8], band: Band, fail: Option<usize>) -> (Vec<Ask>, Pulled) {
    let mut asks = Vec::new();
    let mut pulled = stream.begin(band);
    while let Pulled::Ask(ask) = pulled {
        let mut answer = Answer::default();
        match ask {
            Ask::Go { at: to } => *at = usize::try_from(to).unwrap_or(0),
            Ask::Read { len } if fail == Some(asks.len()) => answer.result = 0x8004_1234_u32.wrapping_add(len.saturating_sub(len)),
            Ask::Read { len } => {
                let end = at.saturating_add(usize::try_from(len).unwrap_or(0)).min(data.len());
                answer.bytes = data.get(*at..end).unwrap_or(&[]).to_vec();
                *at = end;
            }
            Ask::Query { .. } | Ask::AddRef | Ask::Release | Ask::Here | Ask::Back { .. } | Ask::Stat => {}
        }
        asks.push(ask);
        pulled = stream.step(&answer);
    }
    (asks, pulled)
}

fn made() -> (Stream, usize) {
    (Stream::new(BIG[..4096].to_vec(), 18996), 4096)
}

#[test]
fn rows_are_read_as_they_are_needed() {
    let (mut stream, mut at) = made();
    assert_eq!(run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 16 }, None), (vec![], Pulled::Ready));
    assert_eq!(run(&mut stream, &mut at, BIG, Band { top: 16, bottom: 24 }, None), (vec![Ask::Read { len: 4096 }], Pulled::Ready));
    assert_eq!(stream.bytes().len(), 8192);
}

#[test]
fn going_back_reads_from_the_start() {
    let (mut stream, mut at) = made();
    run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 96 }, None);
    let (asks, pulled) = run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 1 }, None);
    assert_eq!((asks, pulled), (vec![Ask::Go { at: 0 }, Ask::Read { len: 4096 }], Pulled::Ready));
    assert_eq!(stream.begin(Band { top: 0, bottom: 1 }), Pulled::Ask(Ask::Go { at: 0 }));
    assert_eq!(stream.step(&Answer { result: 0x8004_1234, ..Answer::default() }), Pulled::Unmeasured);
    // 読み直しを頼んだ流れは、下の行の写しでも先頭へ移る。
    let (mut stream, _) = made();
    stream.rewind();
    assert_eq!(stream.begin(Band { top: 8, bottom: 16 }), Pulled::Ask(Ask::Go { at: 0 }));
}

#[test]
fn a_failed_read_keeps_the_rows_above() {
    let (mut stream, mut at) = made();
    let (_, pulled) = run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 96 }, Some(0));
    assert_eq!(pulled, Pulled::Failed { result: BAD_IMAGE, ready: 16 });
    // 戻る写しは初めから読む。見出しの読みの失敗。
    let (asks, pulled) = run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 96 }, Some(1));
    assert_eq!((asks.first(), pulled), (Some(&Ask::Go { at: 0 }), Pulled::Failed { result: BAD_HEADER, ready: 0 }));
    let (asks, pulled) = run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 8 }, None);
    assert_eq!((asks.first(), pulled), (Some(&Ask::Go { at: 0 }), Pulled::Ready));
}

#[test]
fn a_file_that_ends_early_is_read_once_more() {
    let short = &BIG[..BIG.len() - 2];
    let mut stream = Stream::new(short[..4096].to_vec(), 18994);
    let mut at = 4096;
    let (asks, pulled) = run(&mut stream, &mut at, short, Band { top: 0, bottom: 96 }, None);
    assert_eq!((asks.len(), pulled), (4, Pulled::Ready));
}

#[test]
fn a_restart_that_finds_no_jpeg_fails_the_copy() {
    let (mut stream, mut at) = made();
    run(&mut stream, &mut at, BIG, Band { top: 0, bottom: 96 }, None);
    assert_eq!(stream.begin(Band { top: 0, bottom: 1 }), Pulled::Ask(Ask::Go { at: 0 }));
    assert_eq!(stream.step(&Answer::default()), Pulled::Ask(Ask::Read { len: 4096 }));
    let garbage = Answer { bytes: vec![0; 16], ..Answer::default() };
    assert_eq!(stream.step(&garbage), Pulled::Failed { result: BAD_HEADER, ready: 0 });
    assert_eq!(stream.begin(Band { top: 0, bottom: 1 }), Pulled::Ask(Ask::Go { at: 0 }));
}

proptest::proptest! {
    /// 帯は矩形の上の端から高さの分の行。下の端が上より前の帯は空。
    #[test]
    fn a_band_covers_the_rows_of_its_rectangle(y in 0_u32..1000, height in 0_u32..1000, end in 0_u32..2000) {
        let band = Band::of(sake_image::Rect { x: 0, y, size: sake_image::Size { width: 1, height } });
        proptest::prop_assert_eq!((band.top, band.bottom), (y, y.saturating_add(height)));
        proptest::prop_assert_eq!(band.height(), height);
        proptest::prop_assert_eq!(Band { top: y, bottom: end }.height(), end.saturating_sub(y));
    }
}

#[test]
fn another_scale_reads_from_the_start() {
    let (mut stream, _) = made();
    stream.scaled(Shrink::Whole);
    assert_eq!(stream.begin(Band { top: 0, bottom: 16 }), Pulled::Ready);
    stream.scaled(Shrink::Half);
    assert_eq!(stream.begin(Band { top: 16, bottom: 24 }), Pulled::Ask(Ask::Go { at: 0 }));
}

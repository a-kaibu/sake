use super::super::fake::Fake;
use super::*;

const BIG: &[u8] = include_bytes!("../../../../sake-image/src/file/jpeg/consume/data/big.jpg");

/// `data` の流れでデコーダーを作る。`fail` 番目 (1 から) の読みは失敗する。名乗りより後の呼び順と結果を返す。
fn open(data: &[u8], fail: &[u32]) -> (String, Next) {
    let (mut opening, mut ask) = Opening::new(24);
    let mut stream = Fake::new(data);
    let mut reads = 0_u32;
    loop {
        let answer = match ask {
            Ask::Query { .. } | Ask::AddRef | Ask::Release => Answer { result: 0x8000_4002, ..Answer::default() },
            Ask::Stat => Answer { value: u64::try_from(data.len()).unwrap_or(0), ..Answer::default() },
            Ask::Read { .. } => {
                reads = reads.saturating_add(1);
                let failed = fail.contains(&reads);
                let answer = if failed { Answer { result: 0x8004_1234, ..Answer::default() } } else { stream.answer(&ask) };
                if failed {
                    stream.log.push("r!".to_owned());
                }
                answer
            }
            Ask::Here | Ask::Back { .. } | Ask::Go { .. } => stream.answer(&ask),
        };
        match opening.step(&answer) {
            Next::Ask(next) => ask = next,
            done @ (Next::Opened(_) | Next::Bitmap(_) | Next::Jpeg(_) | Next::Gif { .. } | Next::Animated { .. } | Next::Refused(_) | Next::Accepted | Next::Unmeasured) => {
                let trace = stream.trace();
                let from = trace.rfind("s1:0 s0:0n s1:0").unwrap_or(0);
                return (trace[from..].to_owned(), done);
            }
        }
    }
}

#[test]
fn a_jpeg_is_read_in_the_order_of_windows() {
    let (trace, done) = open(BIG, &[]);
    assert_eq!(trace, "s1:0 s0:0n s1:0 s1:0 r4096");
    let Next::Jpeg(found) = done else { panic!("{done:?}") };
    assert_eq!((found.base, found.size, found.bytes.len()), (0, 18996, 4096));
}

#[test]
fn failures_follow_windows() {
    // 1 回目の読みは名乗り。
    assert_eq!(open(BIG, &[2]).1, Next::Refused(BAD_HEADER));
    let mut padded = BIG[..2].to_vec();
    padded.extend_from_slice(&[0xff, 0xfe, 0x23, 0x2a]);
    padded.resize(9006, b'x');
    padded.extend_from_slice(&BIG[2..]);
    let (trace, done) = open(&padded, &[3]);
    assert_eq!(trace, "s1:0 s0:0n s1:0 s1:0 r4096 r! r4096 r4096");
    assert!(matches!(done, Next::Jpeg(_)), "{done:?}");
    assert_eq!(open(&padded, &[3, 4]).1, Next::Unmeasured);
    assert_eq!(open(&BIG[..100], &[]).1, Next::Unmeasured);
}

use super::*;

const PROGRESSIVE: &[u8] = include_bytes!("../../../../../sake-image/src/file/jpeg/consume/data/prog420.jpg");

fn made() -> (Stream, usize) {
    (Stream::new(PROGRESSIVE[..4096].to_vec(), 4650), 4096)
}

fn all() -> Band {
    Band { top: 0, bottom: 96 }
}

#[test]
fn a_progressive_picture_is_read_twice() {
    let read = Ask::Read { len: 4096 };
    let (mut stream, mut at) = made();
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, Band { top: 0, bottom: 8 }, None), (vec![read, Ask::Go { at: 0 }, read], Pulled::Ready));
    assert_eq!((stream.bytes().len(), stream.decodable()), (4096, PROGRESSIVE));
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, Band { top: 17, bottom: 32 }, None), (vec![read], Pulled::Ready));
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, Band { top: 30, bottom: 34 }, None), (vec![Ask::Go { at: 0 }, read, read], Pulled::Ready));
}

#[test]
fn failures_of_a_progressive_picture() {
    let (mut stream, mut at) = made();
    let failed = Pulled::Failed { result: BAD_IMAGE, ready: 0 };
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), Some(0)).1, failed);
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), None), (vec![], failed));
    let (mut stream, mut at) = made();
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), Some(2)).1, Pulled::Failed { result: BAD_HEADER, ready: 0 });
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), None), (vec![], Pulled::Unmeasured));
    let (mut stream, mut at) = made();
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), Some(3)).1, Pulled::Failed { result: BAD_IMAGE, ready: 30 });
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), None).1, Pulled::Ready);
}

#[test]
fn other_readers_of_a_progressive_picture_are_not_measured() {
    let (mut stream, mut at) = made();
    stream.relay();
    assert_eq!(run(&mut stream, &mut at, PROGRESSIVE, all(), None).1, Pulled::Unmeasured);
}

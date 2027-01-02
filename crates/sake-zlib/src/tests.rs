use proptest::prelude::*;
use zlib_rs::{DeflateFlush, Inflate, InflateFlush};

use super::Inflater;

/// `data` を圧縮した zlib の流れ。
fn packed(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0; data.len().saturating_mul(2).saturating_add(64)];
    let mut deflate = zlib_rs::Deflate::new(6, true, 15);
    assert_eq!(deflate.compress(data, &mut out, DeflateFlush::Finish), Ok(zlib_rs::Status::StreamEnd));
    out.truncate(usize::try_from(deflate.total_out()).unwrap());
    out
}

/// `stream` を `sizes` の長さずつ渡して解いた中身と、最後の戻り値。
fn stepped(inflater: &mut Inflater, stream: &[u8], sizes: &[(usize, usize)]) -> (Vec<u8>, i32) {
    let (mut at, mut data, mut code) = (0_usize, Vec::new(), 0);
    for &(give, room) in sizes.iter().cycle().take(100_000) {
        let mut out = vec![0; room];
        let end = stream.len().min(at.saturating_add(give));
        let step = inflater.step(stream.get(at..end).unwrap(), &mut out);
        at = at.saturating_add(step.used);
        data.extend_from_slice(out.get(..step.made).unwrap());
        code = step.code;
        if code != 0 && code != -5 {
            break;
        }
    }
    (data, code)
}

proptest! {
    #[test]
    fn steps_match_a_single_call_of_zlib_rs(data in proptest::collection::vec(0_u8..6, 0..3000), sizes in proptest::collection::vec((1_usize..40, 1_usize..200), 1..6)) {
        let stream = packed(&data);
        let mut whole = vec![0; data.len().saturating_add(1)];
        let mut one = Inflate::new(true, 15);
        prop_assert_eq!(one.decompress(&stream, &mut whole, InflateFlush::NoFlush), Ok(zlib_rs::Status::StreamEnd));
        let (made, code) = stepped(&mut Inflater::new().unwrap(), &stream, &sizes);
        prop_assert_eq!(code, 1);
        prop_assert_eq!(&made, &data);
        prop_assert_eq!(made.len(), usize::try_from(one.total_out()).unwrap());
    }

    #[test]
    fn a_copy_continues_like_the_original(data in proptest::collection::vec(0_u8..6, 100..2000), cut in 3_usize..60) {
        let stream = packed(&data);
        let mut first = Inflater::new().unwrap();
        let mut out = vec![0; 64];
        let cut = cut.min(stream.len().saturating_sub(1));
        let step = first.step(stream.get(..cut).unwrap(), &mut out);
        let mut second = first.copied().unwrap();
        let rest = stream.get(step.used..).unwrap();
        let (mut a, mut b) = (vec![0; data.len()], vec![0; data.len()]);
        let one = first.step(rest, &mut a);
        let two = second.step(rest, &mut b);
        prop_assert_eq!(one, two);
        prop_assert_eq!(a, b);
    }
}

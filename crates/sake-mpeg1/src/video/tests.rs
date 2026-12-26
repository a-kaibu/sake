use proptest::prelude::*;

use super::Video;
use crate::system::{Payload, Ticks};

/// 16 × 16 の列のヘッダ。
const SEQUENCE: [u8; 12] = [0, 0, 1, 0xB3, 0x01, 0x00, 0x10, 0x14, 0xFF, 0xFF, 0xE1, 0x08];

proptest! {
    /// 組 (GOP) の時刻は、読んだ所より後で最初の組の頭に書かれた 25 ビット。組が無いか、頭が途中で終われば無い。
    #[test]
    fn the_time_of_the_next_group_is_found(parts in prop::collection::vec((prop::sample::select(vec![0xB8u8, 0x00, 0x01, 0xB2, 0xB5]), any::<[u8; 4]>().prop_map(|body| body.map(|byte| byte | 2))), 0..6), cut in 0..10usize) {
        let mut stream = SEQUENCE.to_vec();
        for (code, body) in &parts {
            stream.extend_from_slice(&[0, 0, 1, *code]);
            stream.extend_from_slice(body);
        }
        // 後ろを切るのは、最後の部分の中だけ。
        let cut = if parts.is_empty() { 0 } else { cut.min(8) };
        stream.truncate(stream.len().saturating_sub(cut));
        let whole = parts.len().saturating_sub(usize::from(cut > 0));
        let first = parts.iter().take(whole).find(|(code, _)| *code == 0xB8).map(|(_, body)| u32::from_be_bytes(*body) >> 7);
        prop_assert_eq!(Video::open(stream).unwrap().group_time(), first);
    }

    /// 時刻は、それを書いた組の始まる位置に付く。続けて渡しても、位置は読み終えた分だけ手前になる。
    #[test]
    fn times_stay_where_their_packets_begin(sizes in prop::collection::vec((1..9usize, any::<bool>()), 1..9), whole in 0..9usize) {
        let head = [Payload { start: None, data: SEQUENCE.to_vec() }];
        let rest = sizes.iter().zip(1..).map(|((size, timed), number)| Payload { start: Ticks::default().after(number).filter(|_| *timed), data: vec![0xFF; *size] });
        let payloads: Vec<Payload> = head.into_iter().chain(rest).collect();
        let (first, later) = payloads.split_at(whole.saturating_add(1).min(payloads.len()));
        let mut video = Video::timed(first).unwrap();
        prop_assert_eq!(video.unread(), first.iter().map(|payload| payload.data.len()).sum::<usize>().saturating_sub(4));
        for payload in later {
            video.feed(payload);
        }
        // 開始符号の 4 バイトは読み終えていて、初めて続きを渡した時に捨てる。
        let mut at = if later.is_empty() { SEQUENCE.len() } else { SEQUENCE.len().saturating_sub(4) };
        for payload in payloads.iter().skip(1) {
            prop_assert_eq!(video.marks.take(at.saturating_sub(1)), None);
            prop_assert_eq!(video.marks.take(at), payload.start);
            at = at.saturating_add(payload.data.len());
        }
    }
}

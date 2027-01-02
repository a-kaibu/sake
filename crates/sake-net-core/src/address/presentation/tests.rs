//! 住所の文字列の読み書きを、標準ライブラリの読み方と比べる。

use core::net::{Ipv4Addr, Ipv6Addr};

use proptest::prelude::*;

use super::*;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 0 の組の多い IPv6 の住所。
fn sixes() -> impl Strategy<Value = [u8; 16]> {
    prop::array::uniform8(prop_oneof![Just(0u16), Just(0xffff), Just(0x5efe), Just(0x200), any::<u16>()]).prop_map(|parts| {
        let mut bytes = [0u8; 16];
        for (pair, value) in bytes.chunks_mut(2).zip(parts) {
            pair.copy_from_slice(&value.to_be_bytes());
        }
        bytes
    })
}

proptest! {
    /// 書いた文字列は、この読み方でも標準ライブラリの読み方でも同じ住所になる。
    #[test]
    fn every_address_reads_back(short in any::<[u8; 4]>(), long in sixes()) {
        let text = written(Binary::Four(short));
        prop_assert_eq!(four(&units(&text)), Parsed { written: short.to_vec(), whole: true });
        prop_assert_eq!(text.parse::<Ipv4Addr>().ok().map(|address| address.octets()), Some(short));
        let text = written(Binary::Six(long));
        prop_assert_eq!(six(&units(&text)), Parsed { written: long.to_vec(), whole: true });
        prop_assert_eq!(text.parse::<Ipv6Addr>().ok().map(|address| address.octets()), Some(long));
    }

    /// 標準ライブラリが読む IPv6 の文字列は、同じ住所として読む。
    #[test]
    fn it_reads_what_the_standard_library_reads(text in "[0-9a-f:.]{0,20}") {
        if let Ok(address) = text.parse::<Ipv6Addr>() {
            prop_assert_eq!(six(&units(&text)), Parsed { written: address.octets().to_vec(), whole: true });
        }
    }

    /// IPv4 の全体が住所かは、標準ライブラリと同じ。
    #[test]
    fn it_reads_the_four_the_standard_library_reads(text in "[0-9.x ]{0,16}") {
        let read = four(&units(&text));
        prop_assert_eq!(read.whole.then_some(read.written), text.parse::<Ipv4Addr>().ok().map(|address| address.octets().to_vec()));
    }

    /// どの文字列でも、書くのは住所の長さまで。
    #[test]
    fn it_writes_at_most_an_address(text in "[0-9a-f:.%]{0,48}") {
        let read = six(&units(&text));
        prop_assert!(read.written.len() <= 16);
        prop_assert!(!read.whole || read.written.len() == 16);
    }
}

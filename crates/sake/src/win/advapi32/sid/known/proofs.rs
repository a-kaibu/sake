//! 決まった SID の表と作り方の証明 (`fixed`・`made`・`matches`)。表の値そのものは guest/sids.c の縦断試験。

use super::{Known, fixed, made, matches};

/// どの権限と 6 個までの部分でも、決まった SID のバイトは頭と部分の並びで、使う長さは部分の数の言う大きさ。
/// 領域の種類は S-1-5-21 の後の三つの部分のどの値でも当てはまり、作れない種類はログオンの種類の他は当てはまらない。
#[kani::proof]
#[kani::unwind(33)]
fn known_sids_match_only_themselves() {
    let authority: u8 = kani::any();
    let parts: [u32; 6] = kani::any();
    let count: usize = kani::any();
    kani::assume(count <= 6);
    let Some((bytes, len)) = fixed(authority, &parts[..count]) else { panic!("6 個までは収まる") };
    assert_eq!(len, 8 + 4 * count);
    assert_eq!((bytes[0], usize::from(bytes[1]), bytes[7]), (1, count, authority));
    assert_eq!(bytes[2..7], [0; 5]);
    let at: usize = kani::any();
    kani::assume(at < count);
    assert_eq!(u32::from_le_bytes([bytes[8 + 4 * at], bytes[9 + 4 * at], bytes[10 + 4 * at], bytes[11 + 4 * at]]), parts[at]);
}

/// 領域の種類は、S-1-5-21 の後の三つの部分と最後の部分が合う 28 バイトだけに当てはまる。作れない種類は、ログオンの種類で
/// S-1-5-5 の 20 バイトのときだけ当てはまる。
#[kani::proof]
#[kani::unwind(13)]
fn known_sid_shapes() {
    let sid: [u8; 28] = kani::any();
    let part: u32 = kani::any();
    let kind: u32 = kani::any();
    let head = sid[0] == 1 && sid[2..7] == [0; 5] && sid[7] == 5 && sid[9..12] == [0; 3];
    let domain = head && sid[1] == 5 && sid[8] == 21 && sid[24..] == part.to_le_bytes();
    assert_eq!(matches(Known::Domain(part), kind, &sid), domain);
    assert!(!matches(Known::Domain(part), kind, &sid[..24]));
    let logon = head && sid[1] == 3 && sid[8] == 5 && kind == 21;
    assert_eq!(matches(Known::None, kind, &sid[..20]), logon);
    assert!(!matches(Known::None, kind, &sid));
}

/// どの領域でも、部分が 15 個より少なければ、頭の数だけが 1 増えて後に決まった部分が付く。15 個なら断る。
#[kani::proof]
#[kani::unwind(25)]
fn domain_sids_append_one_part() {
    let domain: [u8; 24] = kani::any();
    let part: u32 = kani::any();
    match made(Known::Domain(part), Some(&domain)) {
        None => assert!(domain[1] >= 15),
        Some(sid) => {
            assert!(domain[1] < 15);
            assert_eq!(sid.len(), 28);
            assert_eq!(sid[1], domain[1] + 1);
            let at: usize = kani::any();
            kani::assume(at < 24 && at != 1);
            assert_eq!(sid[at], domain[at]);
            assert_eq!(sid[24..], part.to_le_bytes());
        }
    }
    assert!(made(Known::Domain(part), None).is_none());
}

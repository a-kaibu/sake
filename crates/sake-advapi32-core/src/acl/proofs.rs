//! 一覧の項目の形・歩き・入れ方の証明 (`shape`・`stored_size`・`sid_in`・`ace_at`・`step`・`inserted`)。ゲストのメモリの読み書きと、
//! 一覧の全体の正しさは guest/acls.c と guest/aclforms.c の縦断試験。

use super::edit::{Step, ace_size, inserted, placeable, step, stored_size};
use super::{HEAD, Shape, ace_at, shape, sid_in, word};
use crate::sid::len as sid_len;

/// 全ての版・種類・旗で、SID の場所は 4 の倍数で項目の頭より後。物の種類のある項目は版 4 だけ。大きさは切り下げで、4 の倍数。
#[kani::proof]
#[kani::unwind(1)]
fn acl_shapes() {
    let (revision, kind, flags): (u8, u8, u32) = (kani::any(), kani::any(), kani::any());
    let object = matches!(kind, 5..=8 | 11 | 12 | 15 | 16);
    match shape(revision, kind, flags) {
        Shape::Sid(at) => {
            assert!(at.is_multiple_of(4) && (8..=44).contains(&at));
            assert_eq!(at == 8, !object);
            assert!(!object || revision >= 4);
        }
        Shape::Refused => assert!((object && revision < 4) || (kind == 4 && revision <= 2)),
        Shape::Free => assert!(kind > 0x15),
        Shape::Pair => assert!(kind == 4),
        Shape::Attribute | Shape::Policy | Shape::Filter => assert!((0x12..=0x15).contains(&kind)),
    }
    assert!(placeable(kind, revision) || matches!(shape(revision, kind, flags), Shape::Refused));
    let size: u32 = kani::any();
    match stored_size(size) {
        None => assert!(size > 0xFFFC),
        Some(stored) => assert!(stored % 4 == 0 && u32::from(stored) <= size && size - u32::from(stored) < 4),
    }
    let count: u8 = kani::any();
    kani::assume(count <= 15);
    assert_eq!(usize::from(ace_size(count)), 8 + sid_len(count));
}

/// 20 バイトのどの一覧でも、歩いた先は頭と終わりの間で、番号ごとに項目の大きさだけ進む。どの SID の答えも項目に収まる。
#[kani::proof]
#[kani::unwind(6)]
fn acl_walks() {
    let bytes: [u8; 20] = kani::any();
    let index: usize = kani::any();
    kani::assume(index < 3);
    if let Some(next) = ace_at(&bytes, index + 1) {
        assert!((HEAD..=bytes.len()).contains(&next));
        let Some(at) = ace_at(&bytes, index) else { panic!("次の項目へ歩けるなら、その前へも歩ける") };
        assert_eq!(word(&bytes, at + 2), Some(next - at));
    }
    let at: usize = kani::any();
    if let Some(len) = sid_in(&bytes, at) {
        assert!(at + len <= bytes.len() && len >= 8 && bytes[at] % 16 == 1);
    }
    let (place, size, len): (u32, u16, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(place < len);
    match step(place, size, len) {
        Step::Next(next) => assert!(place < next && next < len && next - place == u32::from(size)),
        Step::End => assert!(size > 0 && len - place == u32::from(size)),
        Step::Cut => assert!(len - place < u32::from(size)),
        Step::Endless => assert!(size == 0),
    }
}

/// 8 バイトの項目が二つまでの一覧の、どの場所に 4 バイトの項目を入れても、前と後の項目は変わらず、入らなければ断る。
#[kani::proof]
#[kani::unwind(30)]
fn acl_inserts() {
    let mut acl: [u8; 28] = kani::any();
    let count: u8 = kani::any();
    kani::assume(count <= 2);
    (acl[4], acl[5]) = (count, 0);
    (acl[10], acl[11]) = (8, 0);
    (acl[18], acl[19]) = (8, 0);
    let index: usize = kani::any();
    kani::assume(index <= usize::from(count));
    let list: [u8; 4] = kani::any();
    let revision: u8 = kani::any();
    let room: usize = if kani::any() { 28 } else { 24 };
    let end = 8 + 8 * usize::from(count);
    let Some(grown) = inserted(&acl[..room], index, &list, 1, revision) else {
        assert!(end + 4 > room);
        return;
    };
    assert_eq!(grown.len(), end + 4);
    assert_eq!((grown[0], grown[4]), (acl[0].max(revision), count + 1));
    let at = 8 + 8 * index;
    assert_eq!(grown[at..at + 4], list);
    let place: usize = kani::any();
    kani::assume((8..end).contains(&place));
    assert_eq!(grown[if place < at { place } else { place + 4 }], acl[place]);
}

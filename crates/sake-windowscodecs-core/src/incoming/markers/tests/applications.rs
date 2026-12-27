//! Exif と Photoshop と XMP の APP の塊の読み順の試験。

use super::*;

/// 名乗りが `name` で中身が `body` の APP1 を持つ、走査の見出しまでの JPEG。
fn with_app1(name: &[u8], body: &[u8]) -> Vec<u8> {
    let mut data = vec![0xff, 0xd8, 0xff, 0xe1];
    data.extend_from_slice(&u16::try_from(name.len().saturating_add(body.len()).saturating_add(2)).unwrap().to_be_bytes());
    data.extend_from_slice(name);
    data.extend_from_slice(body);
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    data
}

#[test]
fn an_exif_segment_is_read_by_its_plan() {
    // 項目の無い IFD。
    let data = with_app1(b"Exif\0\0", b"II*\0\x08\0\0\0\0\0\0\0\0\0");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 24), (6, 6), (12, 8), (20, 2), (22, 4), (20, 2), (22, 4)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
    // TIFF の中身が無ければ、四つ目の項目は読まず、読み手を終える戻りの後で断る。
    let data = with_app1(b"Exif\0\0", b"");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 10), (6, 6)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(0x8898_2f72));
}

#[test]
fn failures_in_photoshop_fields_are_passed_over() {
    // 解像度の項目 (中身 16 バイト) 一つの Photoshop の塊。
    let mut data = vec![0xff, 0xd8, 0xff, 0xed, 0, 44];
    data.extend_from_slice(b"Photoshop 3.0\x008BIM\x03\xed\0\0\0\0\0\x10");
    data.extend_from_slice(&[7; 16]);
    data.extend_from_slice(&[0xff, 0xda, 0, 2]);
    let (whole, done) = run(&data, None);
    assert_eq!(done, Marked::Done);
    let calls = whole.split(' ').count();
    // 失敗は、欄の読みより前の呼び出しと読み手を終える戻りだけが断りになる。
    let refused: Vec<bool> = (0..calls).map(|fail| matches!(run(&data, Some(fail)).1, Marked::Failed(_))).collect();
    let passed = refused.iter().filter(|&&refused| !refused).count();
    assert!(passed > 30, "{passed}: {refused:?}");
    assert_eq!(refused.last(), Some(&true));
}

#[test]
fn an_xmp_segment_is_read_twice() {
    let packet = b"<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"/></rdf:RDF>";
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", packet);
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 76), (35, u32::try_from(packet.len()).unwrap())]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_long_xmp_packet_is_read_in_two_parts() {
    let mut packet = b"<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"/>".to_vec();
    packet.resize(5000, b' ');
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", &packet);
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 76), (35, 4092), (4127, 908)]);
    assert!(trace.ends_with(&format!("s1:0 {items} s1:0 s0:{end}n s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Done);
}

#[test]
fn a_broken_xmp_segment_is_refused_after_its_reads() {
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", b"<a></b>");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 7), (35, 7), (35, 7)]);
    assert!(trace.contains(&format!("{items} s1:0 s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(xmp::INVALID));
    // 根が違うと、開くときと同じ順に読んでから断る。
    let data = with_app1(b"http://ns.adobe.com/xap/1.0/\0", b"<abcde/>");
    let end = data.len();
    let (trace, done) = run(&data, None);
    let items = pieces(end, &[(4, 2), (2, 33), (35, 8), (35, 8)]);
    assert!(trace.contains(&format!("{items} s1:0 s0:{end}n")), "{trace}");
    assert_eq!(done, Marked::Failed(xmp::BAD_HEADER));
}

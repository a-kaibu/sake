use super::Spot;

/// 実体の外は書かず、終わりをまたぐ書き込みは中だけを書く。
#[test]
fn only_the_bytes_inside_the_section_are_written() {
    let data = [1, 2, 3, 4];
    let inside = |offset| Spot { whole: 0x1000, offset }.inside(&data);
    assert_eq!(inside(0), Some(&data[..]));
    assert_eq!(inside(0xFFC), Some(&data[..]));
    assert_eq!(inside(0xFFE), Some(&data[..2]));
    assert_eq!(inside(0x1000), None);
    assert_eq!(inside(u64::MAX), None);
}

//! 楕円の行を、Windows 実機の幅・高さ 1 から 40 の全ての掃引と比べる。
use super::elliptic;
use crate::gdi::region::Region;
use crate::geom::Rect;

/// 測った区間。幅と高さの組ごと (幅が外側) に、下の一行を除く各行の左端と右端 (排他) を 1 バイトずつ、空の行は
/// 0xff 0xff として 16 進にしたもの。
const MEASURED: &str = include_str!("measured40.hex");

#[test]
fn the_ellipses_match_windows_at_every_measured_size() {
    let mut bytes = MEASURED.trim().as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap());
    for width in 1..=40 {
        for height in 1..=40 {
            let mut want = Vec::new();
            for row in 0..height - 1 {
                let (left, right) = (bytes.next().unwrap(), bytes.next().unwrap());
                if left != 0xff {
                    want.push((row, vec![(i64::from(left), i64::from(right))]));
                }
            }
            assert_eq!(elliptic(Rect { left: 0, top: 0, right: width, bottom: height }).points().areas(), Region::of_rows(&want).areas(), "{width}x{height}");
        }
    }
    assert_eq!(bytes.next(), None);
}

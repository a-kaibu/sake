//! 規則を Windows 実機の格子 (guest/gdippath.golden) と照らす。

use super::{Path, admits, ellipse_points};
use proptest::prelude::*;
use sake_vector::real::Real;

const GOLDEN: &str = include_str!("../../../../guest/gdippath.golden");

/// ゲストの every_type の AROUND。
const AROUND: [[u8; 7]; 7] =
    [[0, 1, 1, 1, 1, 1, 1], [0, 3, 3, 3, 1, 1, 1], [0, 3, 3, 3, 3, 3, 3], [0, 1, 0x81, 0, 1, 0x81, 0], [0, 1, 0x81, 1, 1, 1, 1], [0, 1, 0x81, 3, 3, 3, 3], [0, 0x81, 0x81, 1, 0, 1, 1]];
/// ゲストの every_list の KINDS。
const KINDS: [u8; 6] = [0, 1, 3, 0x80, 0x81, 0x83];

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

/// 行の `f<状態>:` より後と同じ形の、道の中身。
fn row(path: &Path) -> String {
    let mut text = format!("f0:{:08x} n0:{:08x} t2: p2:", path.fill, path.nodes.len());
    if !path.nodes.is_empty() {
        text = format!("f0:{:08x} n0:{:08x} t0:", path.fill, path.nodes.len());
        for node in &path.nodes {
            text.push_str(&format!("{:02x}", node.kind));
        }
        text.push_str(" p0:");
        for node in &path.nodes {
            text.push_str(&format!(" {:08x} {:08x}", node.at.x.bits(), node.at.y.bits()));
        }
    }
    text
}

/// 一つの種類だけを全ての値にした 7 点の道と、短い道の種類の全ての並び。
#[test]
fn the_types_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines().filter_map(|line| line.strip_prefix("types ")) {
        let (place, counts) = line.split_once('=').unwrap();
        let (set, at) = place.split_once('.').unwrap();
        let mut types = AROUND[set.parse::<usize>().unwrap()];
        let at: usize = at.parse().unwrap();
        for (kind, count) in (0..=u8::MAX).zip(counts.chars()) {
            types[at] = kind;
            assert_eq!(if admits(&types) { '7' } else { '0' }, count, "{line} {kind}");
            rows += 1;
        }
    }
    let mut lists = GOLDEN.lines().skip_while(|line| !line.starts_with("lists ")).filter_map(|line| line.trim_start_matches("lists ").trim_start().split_once('='));
    for length in 1..6 {
        let total = 6_usize.pow(length);
        let mut answers = String::new();
        while answers.len() < total {
            answers.push_str(lists.next().unwrap().1);
        }
        for (list, answer) in answers.chars().enumerate() {
            let types: Vec<u8> = (0..length).rev().map(|at| KINDS[list / 6_usize.pow(at) % 6]).collect();
            assert_eq!(if admits(&types) { '1' } else { '0' }, answer, "{types:?}");
            rows += 1;
        }
    }
    assert_eq!(rows, 49 * 256 + 6 + 36 + 216 + 1296 + 7776);
}

/// 長方形と楕円の全ての行。
#[test]
fn the_shapes_match_the_windows_grid() {
    let mut rows = 0;
    for line in GOLDEN.lines() {
        let Some((call, answer)) = line.split_once('=') else { continue };
        let Some((name, place)) = call.split_once(' ') else { continue };
        let Ok(place) = <[&str; 4]>::try_from(place.split(' ').collect::<Vec<_>>()) else { continue };
        let place = place.map(|word| if name.ends_with("_i") { Real::from_int(hex(word).cast_signed()) } else { Real::from_bits(hex(word)) });
        let mut path = Path::new(0);
        let status = match name.trim_end_matches("_i") {
            "rectangle" => path.add_rectangle(place),
            "ellipse" => path.add_ellipse(place),
            _ => continue,
        };
        assert_eq!(format!("{} {}", status.code(), row(&path)), answer, "{call}");
        rows += 1;
    }
    assert_eq!(rows, 2 * (66 + 8));
}

proptest! {
    #[test]
    fn an_ellipse_starts_and_ends_at_the_right_middle(x in -100i32..100, y in -100i32..100, width in 0i32..100, height in 0i32..100) {
        let points = ellipse_points([x, y, width, height].map(Real::from_int));
        prop_assert_eq!(points.first(), points.last());
    }
}

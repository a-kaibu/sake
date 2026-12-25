//! 線のグラデーションの長方形・行列・釣鐘の規則を Windows 実機の格子 (guest/gdipline.golden・gdipblend.golden) と照らす。

use super::{Line, mode_angle, wraps};
use crate::blend::Blend;
use crate::Point;
use sake_vector::real::Real;

/// ゲストの INT を最も近い REAL に直す。
fn whole(value: u32) -> Real {
    Real::from_int(value.cast_signed())
}

const SHAPES: &str = include_str!("../../../../guest/gdipline.golden");
const BLENDS: &str = include_str!("../../../../guest/gdipblend.golden");

/// 空白で区切った 16 進の数の並び。
fn words(text: &str) -> Vec<u32> {
    text.split_whitespace().map(|word| u32::from_str_radix(word, 16).unwrap()).collect()
}

/// 筆を作る行の、作り方の名前と引数と答え。
fn made(line: &str) -> Option<(&str, Vec<u32>, &str)> {
    let (question, answer) = line.split_once('=')?;
    let (name, args) = question.split_once(' ')?;
    ["line", "line_i", "mode", "mode_i", "angle", "angle_i"].contains(&name).then(|| (name, words(args), answer))
}

#[test]
fn the_line_shapes_match_the_windows_grid() {
    let mut rows = 0;
    for line in SHAPES.lines() {
        let Some((name, args, answer)) = made(line) else { continue };
        let real = if name.ends_with("_i") { whole } else { Real::from_bits };
        let [a, b, c, d] = [0, 1, 2, 3].map(|at| real(args[at]));
        let wrap = *args.last().unwrap();
        let brush = match args[4..] {
            _ if !wraps(wrap) => {
                assert_eq!(answer, "2 unset", "{line}");
                continue;
            }
            [_] => Line::from_points([Point { x: a, y: b }, Point { x: c, y: d }], [0, 0], wrap),
            [mode, _] => mode_angle(mode).and_then(|angle| Line::angled([a, b, c, d], (angle, true), [0, 0], wrap)),
            [angle, scalable, _] => Line::angled([a, b, c, d], (Real::from_bits(angle), scalable != 0), [0, 0], wrap),
            _ => panic!("{line}"),
        };
        match brush {
            Some(brush) => {
                let hex = |values: &[Real]| values.iter().fold(String::new(), |text, value| format!("{text} {:08x}", value.bits()));
                let want = format!("0 r0:{} m0:{}", hex(&brush.rect), hex(&brush.matrix.elements()));
                assert!(answer.starts_with(&want), "{line}\n{want}");
            }
            None => assert_eq!(answer, "3 null", "{line}"),
        }
        rows += 1;
    }
    assert!(rows > 900, "{rows}");
}

#[test]
fn the_line_sigmas_match_the_windows_grid() {
    let mut rows = 0;
    let mut focus = Real::ZERO;
    for line in BLENDS.lines() {
        if let Some((args, _)) = line.strip_prefix("sigma ").and_then(|line| line.split_once('=')) {
            focus = Real::from_bits(words(args)[0]);
        }
        let Some((_, rest)) = line.strip_prefix("sigma.set=").and_then(|line| line.split_once(" b0:")) else { continue };
        let (factors, rest) = rest.split_once(" / ").unwrap();
        let (count, factors) = factors.split_once(" 0 ").unwrap();
        let (factors, places) = (words(factors), words(rest.split_once(" c0:").unwrap().0));
        let scale = if focus.bits() == 0x3e99_999a { Real::from_bits(0x3f33_3333) } else { Real::ONE };
        let Ok(Blend::Factors(pairs)) = Blend::sigma(focus, scale) else { panic!("{focus:?}") };
        assert_eq!(u32::try_from(pairs.len()), Ok(words(count)[0]));
        assert!(pairs.iter().map(|(factor, _)| factor.bits()).eq(factors), "{focus:?} の係数");
        assert!(pairs.iter().map(|(_, place)| place.bits()).eq(places), "{focus:?} の位置");
        rows += 1;
    }
    assert_eq!(rows, 8);
}

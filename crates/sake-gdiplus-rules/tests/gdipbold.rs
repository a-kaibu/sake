//! 合成太字の実測の表 (guest/gdipbold.golden・guest/gdiptri.golden) が、docs/measured/gdiplus.md に書いた性質を持つことを確かめる。

use std::collections::BTreeMap;

/// 一回の描画: 見出し (字・大きさか幅・書式・ヒント) と、範囲、続く行。
#[derive(Debug, Default)]
struct Drawn<'a> {
    bounds: [i32; 4],
    rest: Vec<&'a str>,
}

type Key<'a> = (&'a str, u32, u32, u32);

fn header(line: &str) -> Option<(Key<'_>, [i32; 4])> {
    let mut words = line.split_whitespace();
    let letter = words.next().filter(|letter| letter.len() == 1 && letter.chars().all(|c| c.is_ascii_uppercase()))?;
    let size = words.next()?.parse().ok()?;
    let style = words.next()?.parse().ok()?;
    let hint = words.next()?.strip_suffix("=0")?.parse().ok()?;
    let mut bounds = [0; 4];
    for bound in &mut bounds {
        *bound = words.next()?.parse().ok()?;
    }
    Some(((letter, size, style, hint), bounds))
}

fn drawings(golden: &str) -> BTreeMap<Key<'_>, Drawn<'_>> {
    let mut drawings = BTreeMap::new();
    let mut at = None;
    for line in golden.lines() {
        if let Some((key, bounds)) = header(line) {
            drawings.insert(key, Drawn { bounds, rest: Vec::new() });
            at = Some(key);
        } else if let Some(drawn) = at.and_then(|key| drawings.get_mut(&key))
            && !line.starts_with("outside")
        {
            drawn.rest.push(line);
        }
    }
    drawings
}

#[test]
fn a_bold_letter_is_one_pixel_wider_and_hints_3_and_4_agree() {
    let drawings = drawings(include_str!("../../../guest/gdipbold.golden"));
    assert_eq!(drawings.len(), 60);
    for (&(letter, size, style, hint), drawn) in &drawings {
        if style == 1 {
            let [left, top, right, bottom] = drawings[&(letter, size, 0, hint)].bounds;
            assert_eq!(drawn.bounds, [left, top, right + 1, bottom], "{letter} {size} {hint}");
        }
        if hint == 4 {
            let other = &drawings[&(letter, size, style, 3)];
            assert_eq!((drawn.bounds, &drawn.rest), (other.bounds, &other.rest), "{letter} {size} {style}");
        }
    }
}

#[test]
fn the_apex_moved_by_the_measured_amount_draws_the_bold_triangle() {
    let drawings = drawings(include_str!("../../../guest/gdiptri.golden"));
    let differing = |letter, width, hint| {
        let style = u32::from(matches!(letter, "A" | "D"));
        drawings[&(letter, width, style, hint)].rest.len()
    };
    for hint in [3, 4] {
        assert_eq!((differing("B", 16, hint), differing("C", 16, hint), differing("E", 4, hint)), (0, 6, 0), "ヒント {hint}");
    }
    assert_eq!(differing("F", 16, 5), 0);
    assert_eq!(drawings[&("G", 4, 0, 5)].rest, ["diff 13 19 ffffe09c ffffffbf", "diff 14 19 ff480074 ff740074"]);
}

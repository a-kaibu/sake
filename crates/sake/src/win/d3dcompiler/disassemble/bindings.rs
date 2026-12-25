//! 割り当ての表の行。

use super::super::resources::Binding;
use super::names;

/// 種類 `kind` の割り当ての、表の字とレジスタの字。
///
/// # 契約
/// - 後: 表の字とレジスタの字。無い種類は `void` と `bug` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> (&str, &str))]
const fn kind(kind: u32) -> (&'static str, &'static str) {
    match kind {
        0 => ("cbuffer", "cb"),
        1 => ("tbuffer", "t"),
        2 | 5 | 7 => ("texture", "t"),
        3 => ("sampler", "s"),
        4 | 6 | 8..=11 => ("UAV", "u"),
        _ => ("void", "bug"),
    }
}

/// 次元 `dimension`・標本の数 `samples` の字。
///
/// # 契約
/// - 後: 次元の名前。多重標本の次元は標本の数 (0 なら付けない) が付く @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号も数もどの値でも
#[flux_rs::spec(fn(u32, u32) -> String)]
fn dimension(dimension: u32, samples: u32) -> String {
    let samples = if samples == 0 { String::new() } else { samples.cast_signed().to_string() };
    match dimension {
        1 => "buf".to_owned(),
        2 => "1d".to_owned(),
        3 => "1darray".to_owned(),
        4 => "2d".to_owned(),
        5 => "2darray".to_owned(),
        6 => format!("2dMS{samples}"),
        7 => format!("2darrayMS{samples}"),
        8 => "3d".to_owned(),
        9 => "cube".to_owned(),
        10 => "cubearray".to_owned(),
        _ => "NA".to_owned(),
    }
}

/// 割り当て `binding` の、名前の後ろの字。
///
/// # 契約
/// - 後: 種類・型・次元・(5.1 の版 `ranged` なら番号)・レジスタ・数・使わない印 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 割り当てはどの値でも
#[flux_rs::spec(fn(&Binding, bool) -> String)]
pub(super) fn row(binding: &Binding, ranged: bool) -> String {
    let [input, start, count, flags, returns, shape, samples] = binding.shape;
    let [space, identity] = binding.space;
    let (name, letter) = kind(input);
    let name = if input == 3 && flags & 2 != 0 { "sampler_c" } else { name };
    let (format, shape) = match input {
        2 | 4 => {
            let components = match flags >> 2 & 3 {
                0 => String::new(),
                more => more.saturating_add(1).to_string(),
            };
            ([names::component(if returns == 9 { 0 } else { returns }), &components].concat(), dimension(shape, samples))
        }
        5 => ("struct".to_owned(), "r/o".to_owned()),
        6 => ("struct".to_owned(), "r/w".to_owned()),
        7 => ("byte".to_owned(), "r/o".to_owned()),
        8 => ("byte".to_owned(), "r/w".to_owned()),
        9 => ("struct".to_owned(), "append".to_owned()),
        10 => ("struct".to_owned(), "consume".to_owned()),
        11 => ("struct".to_owned(), "r/w+cnt".to_owned()),
        _ => ("NA".to_owned(), "NA".to_owned()),
    };
    let number = if ranged { format!(" {:>7}", [letter.to_ascii_uppercase(), identity.to_string()].concat()) } else { String::new() };
    let place = if ranged && space != 0 { format!("{letter}{start},space{space}") } else { format!("{letter}{start}") };
    let count = if count == 0 { "unbounded".to_owned() } else { count.to_string() };
    let unused = if flags & 16 != 0 { " [unused]" } else { "" };
    format!(" {name:>10} {format:>7} {shape:>11}{number} {place:>14} {count:>6} {unused}")
}

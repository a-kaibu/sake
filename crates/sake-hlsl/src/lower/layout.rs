//! 型の成分の数と、置き場での並び方。

use crate::numbers::small;
use sake_num::host_len;
use crate::kinds::{Kind, Major, Number, Scalar, Shape, Type};

/// 1つの成分の置き場: レジスタと、その中の成分。
pub(super) type Address = (u32, u8);

/// 16 バイトの区切りに揃える。
///
/// # 契約
/// - 後: 16 バイトの区切りに揃える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn round(bytes: u32) -> u32 {
    bytes.saturating_add(15) & !15
}

/// 成分の数。物は 1 個と数える。
///
/// # 契約
/// - 後: 成分の数。物は 1 個と数える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> usize)]
pub(super) fn count(kind: &Type) -> usize {
    match &kind.kind {
        Kind::Void | Kind::Null | Kind::Text => 0,
        Kind::Number(number) => usize::from(number.shape.size()),
        Kind::Object(_) => 1,
        Kind::Struct(own) => own.members().iter().map(|member| count(&member.kind)).sum(),
        Kind::Array(element, length) => count(element).saturating_mul(host_len(*length)),
    }
}

/// 成分ごとの元の型。物なら無い。
///
/// # 契約
/// - 後: 成分ごとの元の型。物なら無い @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> Vec<Option<Scalar>>)]
pub(super) fn leaves(kind: &Type) -> Vec<Option<Scalar>> {
    match &kind.kind {
        Kind::Void | Kind::Null | Kind::Text => Vec::new(),
        Kind::Number(number) => vec![Some(number.scalar); usize::from(number.shape.size())],
        Kind::Object(_) => vec![None],
        Kind::Struct(own) => own.members().iter().flat_map(|member| leaves(&member.kind)).collect(),
        Kind::Array(element, length) => {
            let own = leaves(element);
            (0..*length).flat_map(|_| own.iter().copied()).collect()
        }
    }
}

/// 物を持つか。
///
/// # 契約
/// - 後: 物を持つなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> bool)]
pub(super) fn holds(kind: &Type) -> bool {
    match &kind.kind {
        Kind::Object(_) => true,
        Kind::Struct(own) => own.members().iter().any(|member| holds(&member.kind)),
        Kind::Array(element, _) => holds(element),
        Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) => false,
    }
}

/// 行列を横に置くか。`row` は指定の無い時の置き方。
///
/// # 契約
/// - 後: 行列を横に置くか。`row` は指定の無い時の置き方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Number, bool) -> bool)]
pub(super) const fn rows_first(number: Number, row: bool) -> bool {
    match number.major {
        Major::Free => row,
        Major::Row => true,
        Major::Column => false,
    }
}

/// `cbuffer` での大きさと、16 バイトの区切りから始めるか。
///
/// # 契約
/// - 後: `cbuffer` での大きさと、16 バイトの区切りから始めるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type, bool) -> (u32, bool))]
pub(super) fn extent(kind: &Type, row: bool) -> (u32, bool) {
    match &kind.kind {
        Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => (0, false),
        Kind::Number(number) => {
            let unit: u32 = if number.scalar == Scalar::Double { 8 } else { 4 };
            match number.shape {
                Shape::One => (unit, false),
                Shape::Vector(count) => (unit.saturating_mul(u32::from(count)), false),
                Shape::Matrix(rows, columns) => {
                    let (lines, along) = if rows_first(*number, row) { (rows, columns) } else { (columns, rows) };
                    let line = unit.saturating_mul(u32::from(along));
                    (round(line).saturating_mul(u32::from(lines.saturating_sub(1))).saturating_add(line), true)
                }
            }
        }
        Kind::Struct(own) => {
            let mut end = 0;
            for member in own.members() {
                let at = seat(&member.kind, end, row);
                end = at.saturating_add(extent(&member.kind, row).0);
            }
            (end, true)
        }
        Kind::Array(element, length) => {
            let own = extent(element, row).0;
            (round(own).saturating_mul(length.saturating_sub(1)).saturating_add(own), true)
        }
    }
}

/// `cbuffer` で、`end` より後ろに置く時の始まり。
///
/// # 契約
/// - 後: `cbuffer` で、`end` より後ろに置く時の始まり @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type, u32, bool) -> u32)]
pub(super) fn seat(kind: &Type, end: u32, row: bool) -> u32 {
    let (size, aligned) = extent(kind, row);
    if size == 0 {
        return end;
    }
    let wide = kind.innermost().as_number().is_some_and(|number| number.scalar == Scalar::Double);
    let end = if wide { end.saturating_add(7) & !7 } else { end };
    if aligned || (end & 15).saturating_add(size) > 16 { round(end) } else { end }
}

/// `cbuffer` の `start` バイト目に置いた時の、成分ごとの置き場。
///
/// # 契約
/// - 後: `cbuffer` の `start` バイト目に置いた時の、成分ごとの置き場 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type, u32, bool) -> Vec<Address>)]
pub(super) fn packed(kind: &Type, start: u32, row: bool) -> Vec<Address> {
    let address = |bytes: u32| (bytes >> 4, small(host_len((bytes >> 2) & 3)));
    match &kind.kind {
        Kind::Void | Kind::Null | Kind::Text => Vec::new(),
        Kind::Object(_) => vec![address(start)],
        Kind::Number(number) => {
            let unit: u32 = if number.scalar == Scalar::Double { 8 } else { 4 };
            let along = |index: u8| start.saturating_add(unit.saturating_mul(u32::from(index)));
            match number.shape {
                Shape::One => vec![address(start)],
                Shape::Vector(count) => (0..count).map(|index| address(along(index))).collect(),
                Shape::Matrix(rows, columns) => {
                    let first = rows_first(*number, row);
                    let line = round(unit.saturating_mul(u32::from(if first { columns } else { rows })));
                    (0..rows)
                        .flat_map(|down| (0..columns).map(move |across| (down, across)))
                        .map(|(down, across)| {
                            let (line_at, own) = if first { (down, across) } else { (across, down) };
                            address(along(own).saturating_add(line.saturating_mul(u32::from(line_at))))
                        })
                        .collect()
                }
            }
        }
        Kind::Struct(own) => {
            let mut all = Vec::new();
            let mut end = start;
            for member in own.members() {
                let at = seat(&member.kind, end, row);
                all.extend(packed(&member.kind, at, row));
                end = at.saturating_add(extent(&member.kind, row).0);
            }
            all
        }
        Kind::Array(element, length) => {
            let stride = round(extent(element, row).0);
            (0..*length).flat_map(|index| packed(element, start.saturating_add(stride.saturating_mul(index)), row)).collect()
        }
    }
}

/// 添え字で読み書きする並びや表に、`first` のレジスタから置いた時の、成分ごとの置き場と、次の空き。
///
/// # 契約
/// - 後: 添え字で読み書きする並びや表に、`first` のレジスタから置いた時の、成分ごとの置き場と、次の空き @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type, u32) -> (Vec<Address>, u32))]
pub(super) fn spread(kind: &Type, first: u32) -> (Vec<Address>, u32) {
    match &kind.kind {
        Kind::Void | Kind::Null | Kind::Text => (Vec::new(), first),
        Kind::Object(_) => (vec![(first, 0)], first.saturating_add(1)),
        Kind::Number(number) => match number.shape {
            Shape::One => (vec![(first, 0)], first.saturating_add(1)),
            Shape::Vector(count) => ((0..count).map(|lane| (first, lane)).collect(), first.saturating_add(1)),
            Shape::Matrix(rows, columns) => {
                let all = (0..rows).flat_map(|row| (0..columns).map(move |lane| (first.saturating_add(u32::from(row)), lane)));
                (all.collect(), first.saturating_add(u32::from(rows)))
            }
        },
        Kind::Struct(own) => {
            let mut all = Vec::new();
            let mut next = first;
            for member in own.members() {
                let (part, after) = spread(&member.kind, next);
                all.extend(part);
                next = after;
            }
            (all, next)
        }
        Kind::Array(element, length) => {
            let mut all = Vec::new();
            let mut next = first;
            for _ in 0..*length {
                let (part, after) = spread(element, next);
                all.extend(part);
                next = after;
            }
            (all, next)
        }
    }
}

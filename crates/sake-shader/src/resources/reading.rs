//! RDEF の部分の読み方。

use super::*;

/// 型の並びを作る、まだ読んでいない記録の列。
#[derive(Debug, Default)]
struct Pending {
    /// 番号の順の、記録の位置と持ち主の中の位置。
    records: Vec<(u32, u32)>,
}

impl Pending {
    /// 位置 `at` の記録の型に、次の番号を付ける。
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Option<usize>)]
    fn number(&mut self, at: u32, offset: u32) -> Option<usize> {
        let number = self.records.len();
        if number == TYPES {
            return None;
        }
        self.records.push((at, offset));
        Some(number)
    }
}

/// 一つの型の記録を読み、そこから指す型に番号を付ける。
///
/// # 契約
/// - 拒む: 区画の外を指すか、型が多すぎれば `None`
/// - 後: 記録のとおりの型 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 失敗: 変えうる pending — 途中まで番号を付けた後で拒む
#[flux_rs::spec(fn(&Body, bool, (u32, u32), &mut Pending) -> Option<Type>)]
fn read_type(body: &Body<'_>, long: bool, (at, offset): (u32, u32), pending: &mut Pending) -> Option<Type> {
    let [first, second, third, table] = body.words(at)?;
    let [[class, kind], [rows, columns], [elements, count]] = [halves(first), halves(second), halves(third)];
    let mut members = Vec::new();
    for index in 0..count {
        let [label, member, inside] = body.words(Body::entry(crate::body::Table { at: table, stride: 12 }, index)?)?;
        members.push((name(body, label)?, pending.number(member, inside)?));
    }
    let mut read = Type { at, shape: [class, kind, rows, columns, elements, count], offset, name: None, members, under: None, base: None, interface_count: 0, interfaces: Vec::new() };
    if long {
        let [under, base, interfaces, list, label] = body.words(at.checked_add(16)?)?;
        if label != 0 {
            read.name = Some(name(body, label)?);
        }
        if under != 0 {
            read.under = Some(pending.number(under, 0)?);
        }
        if base != 0 {
            read.base = Some(pending.number(base, 0)?);
        }
        read.interface_count = interfaces;
        for index in 0..interfaces {
            read.interfaces.push(pending.number(body.word(Body::entry(crate::body::Table { at: list, stride: 4 }, index)?)?, 0)?);
        }
    }
    Some(read)
}

/// 一つの変数の記録を読む。
///
/// # 契約
/// - 拒む: 区画の外を指すか、型が多すぎれば `None`
/// - 後: 記録のとおりの変数。5.0 より前はテクスチャとサンプラーの始まりが -1、数が 0 @test(sake::guests d3dreflect::the_default_host_matches_windows)
/// - 失敗: 変えうる pending — 型に番号を付けた後で拒む
#[flux_rs::spec(fn(&Body, bool, u32, (usize, u32), &mut Pending) -> Option<Variable>)]
fn read_variable(body: &Body<'_>, long: bool, at: u32, (buffer, buffer_kind): (usize, u32), pending: &mut Pending) -> Option<Variable> {
    let [label, start, size, flags, kind, initial] = body.words(at)?;
    Some(Variable {
        name: name(body, label)?,
        buffer,
        start,
        size,
        flags,
        initial: if initial == 0 { None } else { Some(body.place(initial)?) },
        uses: if long { body.words(at.checked_add(24)?)? } else { [u32::MAX, 0, u32::MAX, 0] },
        kind: pending.number(kind, 0)?,
        slot: if buffer_kind == INTERFACE_POINTERS { Some(start) } else { None },
    })
}

/// 一つの割り当ての記録を読む。
///
/// # 契約
/// - 拒む: 区画の外を指せば `None`
/// - 後: 記録のとおりの割り当て。空間と番号の無い版では、空間は 0、番号は始まりと同じ @kani(d3dcompiler_bindings) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[must_use]
pub fn read_binding(body: &Body<'_>, spaced: bool, at: u32) -> Option<Binding> {
    let [label, kind, returned, dimension, samples, point, count, flags] = body.words(at)?;
    Some(Binding {
        name: name(body, label)?,
        shape: [kind, point, count, flags, returned, dimension, samples],
        space: if spaced { body.words(at.checked_add(32)?)? } else { [0, point] },
    })
}

/// 反映の情報の区画 `body` を読む。
///
/// # 契約
/// - 拒む: 区画の外を指すか、型が多すぎるか、記録の大きさの並びが版のとおりでなければ (Windows は書かれた大きさで表を読む)、`None`
/// - 後: 区画のとおりの、記録の順の定数バッファ・変数・型・割り当て @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[must_use]
pub fn read_resources(body: &Body<'_>) -> Option<Resources> {
    let [buffers, buffer_table, bindings, binding_table, version, flags, creator] = body.words(0)?;
    let model = version & 0xFFFF;
    let long = model >= 0x500;
    let spaced = model >= 0x501;
    let tags = if spaced { [RD11, RANGED] } else { [RD11, RD11] };
    let layout = |tag: u32| body.words(28) == Some([tag, 60, 24, if spaced { 40 } else { 32 }, 40, 36, 12]);
    let standard = if long { tags.map(layout).contains(&true) } else { !matches!(body.word(28), Some(RD11 | RANGED)) };
    if !standard {
        return None;
    }
    let mut read = Resources { creator: Some(body.place(creator)?), flags, slots: if long { body.word(56)? } else { 0 }, ..Resources::default() };
    let mut pending = Pending::default();
    for index in 0..buffers {
        let [label, count, table, size, flags, kind] = body.words(Body::entry(crate::body::Table { at: buffer_table, stride: 24 }, index)?)?;
        let first = read.variables.len();
        for variable in 0..count {
            let at = Body::entry(crate::body::Table { at: table, stride: if long { 40 } else { 24 } }, variable)?;
            read.variables.push(read_variable(body, long, at, (read.buffers.len(), kind), &mut pending)?);
        }
        read.buffers.push(Buffer { name: name(body, label)?, kind, size, flags, count, variables: first..read.variables.len() });
    }
    for index in 0..bindings {
        read.bindings.push(read_binding(body, spaced, Body::entry(crate::body::Table { at: binding_table, stride: if spaced { 40 } else { 32 } }, index)?)?);
    }
    while let Some(&record) = pending.records.get(read.types.len()) {
        read.types.push(read_type(body, long, record, &mut pending)?);
    }
    Some(read)
}

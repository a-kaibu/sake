//! 反映の情報の区画 (RDEF) から、定数バッファ・変数・型・割り当てを読む。
//!
//! 頭は「定数バッファの数と表、割り当ての数と表、版、旗、作り手の名前」で、版 5.0 からは型と変数の記録が長くなり、頭の 15 語目に
//! インターフェイスの数が付く。5.1 からは割り当ての記録に空間と番号が付く。

use sake_save::Save;
use super::body::{Body, Place};

/// 型の数の上限。壊れた区画の、自分に戻る型をたどり続けないために置く。
const TYPES: usize = 1 << 16;

/// 記録の大きさの並び (頭・定数バッファ・割り当て・変数・型・構造体の要素) の、版 5.0 の印 `RD11`。
const RD11: u32 = 0x3131_4452;
/// 版 5.1 の、記録の大きさの並びの印。
const RANGED: u32 = 0x2544_1313;
/// D3D_CT_INTERFACE_POINTERS (インターフェイスの変数の入る定数バッファ)。
const INTERFACE_POINTERS: u32 = 2;

/// 名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Name {
    /// 入れ物の中の位置。
    #[save(1)]
    pub place: Place,
    /// 終わりの 0 の前までの文字。
    #[save(2)]
    pub text: Vec<u8>,
}

/// 定数バッファ。
#[derive(Debug, Save)]
pub struct Buffer {
    /// 名前。
    #[save(1)]
    pub name: Name,
    /// 種類 (D3D_CBUFFER_TYPE)。
    #[save(2)]
    pub kind: u32,
    /// 大きさ。
    #[save(3)]
    pub size: u32,
    /// 旗。
    #[save(4)]
    pub flags: u32,
    /// 変数の数。
    #[save(5)]
    pub count: u32,
    /// 変数の番号。
    #[save(6)]
    pub variables: core::ops::Range<usize>,
}

/// 変数。
#[derive(Debug, Save)]
pub struct Variable {
    /// 名前。
    #[save(1)]
    pub name: Name,
    /// 定数バッファの番号。
    #[save(2)]
    pub buffer: usize,
    /// 定数バッファの中の位置。
    #[save(3)]
    pub start: u32,
    /// 大きさ。
    #[save(4)]
    pub size: u32,
    /// 旗。
    #[save(5)]
    pub flags: u32,
    /// 初期値。
    #[save(6)]
    pub initial: Option<Place>,
    /// 使うテクスチャとサンプラーの始まりと数 (5.0 より前は決まった値)。
    #[save(7)]
    pub uses: [u32; 4],
    /// 型の番号。
    #[save(8)]
    pub kind: usize,
    /// インターフェイスの番号の始まり (インターフェイスの変数でなければ無い)。
    #[save(9)]
    pub slot: Option<u32>,
}

/// 型。同じ記録を指す型も、使われる所ごとに別の番号になる。
#[derive(Debug, Save)]
pub struct Type {
    /// 区画の中の記録の位置。型が同じかはこれで決まる。
    #[save(1)]
    pub at: u32,
    /// 種類・要素の型・行・列・配列の長さ・持つ変数の数。
    #[save(2)]
    pub shape: [u32; 6],
    /// 持ち主の中の位置。
    #[save(3)]
    pub offset: u32,
    /// 名前 (5.0 より前は無い)。
    #[save(4)]
    pub name: Option<Name>,
    /// 持つ変数の名前と型の番号。
    #[save(5)]
    pub members: Vec<(Name, usize)>,
    /// 配列や変数の元のインターフェイスの型の番号。
    #[save(6)]
    pub under: Option<usize>,
    /// 基のクラスの型の番号。
    #[save(7)]
    pub base: Option<usize>,
    /// 実装するインターフェイスの数。
    #[save(8)]
    pub interface_count: u32,
    /// 実装するインターフェイスの型の番号。
    #[save(9)]
    pub interfaces: Vec<usize>,
}

/// 割り当て。
#[derive(Debug, Save)]
pub struct Binding {
    /// 名前。
    #[save(1)]
    pub name: Name,
    /// 種類・始まり・数・旗・返す型・次元・標本の数。
    #[save(2)]
    pub shape: [u32; 7],
    /// 空間と番号 (Direct3D 12 の答えにだけ載る)。
    #[save(3)]
    pub space: [u32; 2],
}

/// 反映の情報。
#[derive(Debug, Default, Save)]
pub struct Resources {
    /// 作り手の名前の位置。
    #[save(1)]
    pub creator: Option<Place>,
    /// 翻訳したときの旗。
    #[save(2)]
    pub flags: u32,
    /// 定数バッファ。
    #[save(3)]
    pub buffers: Vec<Buffer>,
    /// 変数。
    #[save(4)]
    pub variables: Vec<Variable>,
    /// 型。
    #[save(5)]
    pub types: Vec<Type>,
    /// 割り当て。
    #[save(6)]
    pub bindings: Vec<Binding>,
    /// インターフェイスの数。
    #[save(7)]
    pub slots: u32,
}

/// `at` の名前。
///
/// # 契約
/// - 拒む: 区画の外か、終わりの 0 が無ければ `None`
/// - 後: 位置と文字 @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
#[must_use]
pub fn name(body: &Body<'_>, at: u32) -> Option<Name> {
    Some(Name { place: body.place(at)?, text: body.text(at)?.to_vec() })
}

/// 語 `word` の下と上の 16 ビット。
///
/// # 契約
/// - 後: 下と上の 16 ビット @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
const fn halves(word: u32) -> [u32; 2] {
    [word & 0xFFFF, word >> 16]
}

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
/// - 変える: pending
/// - 失敗: 変えうる pending — 途中まで番号を付けた後で拒む
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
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
/// - 変える: pending
/// - 失敗: 変えうる pending — 型に番号を付けた後で拒む
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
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
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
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
///
/// 篩型で絞らない: 中身はどの値でも (壊れた区画を拒むのが仕事)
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

/// インターフェイスの配列に割り当てた番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slots {
    /// 始まりの番号。割り当てが無ければ `None`。
    pub first: Option<u32>,
    /// 配列の要素の数。
    pub size: u32,
}

/// 番号が `first` から始まる `size` 個のインターフェイスの変数の、配列の `index` 番目の番号。
///
/// # 契約
/// - 後: インターフェイスの変数の、大きさより小さい番号だけが始まりからの番号で、他は -1 @test(sake::guests d3dreflectkin::the_default_host_matches_windows) @kani(d3dcompiler_interface_slots)
///
/// 篩型で絞らない: 番号はどの値でも (外は -1)
#[must_use]
pub const fn interface_slot(Slots { first, size }: Slots, index: u32) -> u32 {
    match first {
        Some(first) if index < size => first.wrapping_add(index),
        _ => u32::MAX,
    }
}

impl Resources {
    /// 型 `kind` か、その基のクラスのどれかが `wanted` を満たすか。
    ///
    /// # 契約
    /// - 後: 基のクラスを順にたどった型のどれかで真 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無い番号は偽)
    fn lineage(&self, kind: usize, wanted: impl Fn(&Type) -> bool) -> bool {
        let mut next = Some(kind);
        while let Some(kind) = next.and_then(|number| self.types.get(number)) {
            if wanted(kind) {
                return true;
            }
            // 番号は指す側より後に付くので、必ず終わる。
            next = kind.base;
        }
        false
    }

    /// 型 `kind` が、記録 `wanted` の型かその派生か。
    ///
    /// # 契約
    /// - 後: 自分か基のクラスのどれかの記録が `wanted` なら真 @kani(d3dcompiler_type_relations) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号も位置もどの値でも (比べるだけ)
    #[must_use]
    pub fn descends(&self, kind: usize, wanted: u32) -> bool {
        self.lineage(kind, |one| one.at == wanted)
    }

    /// 型 `kind` が、記録 `wanted` のインターフェイスを実装するか。
    ///
    /// # 契約
    /// - 後: 自分か基のクラスのどれかの、実装するインターフェイスの記録が `wanted` なら真 @kani(d3dcompiler_type_relations) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号も位置もどの値でも (比べるだけ)
    #[must_use]
    pub fn implements(&self, kind: usize, wanted: u32) -> bool {
        self.lineage(kind, |one| one.interfaces.iter().any(|&number| self.types.get(number).is_some_and(|face| face.at == wanted)))
    }
}

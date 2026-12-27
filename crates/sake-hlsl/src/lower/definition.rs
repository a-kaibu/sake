//! 資源の区画 (RDEF)。

use crate::numbers::short;
use sake_num::host_len;
use std::rc::Rc;

use crate::kinds::{Kind, Label, Major, Scalar, Shape, Type};
use crate::lower::layout;
mod entries;

/// `cbuffer` の中の変数。
#[derive(Clone, Debug)]
pub(super) struct Entry {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 型。
    pub(super) kind: Type,
    /// 位置。
    pub(super) start: u32,
    /// 使われたか。
    pub(super) used: bool,
    /// 初めの値。
    pub(super) initial: Option<Vec<u32>>,
}

/// `cbuffer`。
#[derive(Clone, Debug)]
pub(super) struct Buffer {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 変数。
    pub(super) entries: Vec<Entry>,
    /// 大きさ。
    pub(super) size: u32,
    /// `tbuffer` か。
    pub(super) texture: bool,
}

/// 割り当て。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    /// 名前。
    pub(super) name: Vec<u8>,
    /// 種類。
    pub(super) kind: u32,
    /// 答えの型。
    pub(super) returns: u32,
    /// 次元。
    pub(super) dimension: u32,
    /// 標本の数。
    pub(super) samples: u32,
    /// 番号。
    pub(super) slot: u32,
    /// 数。
    pub(super) count: u32,
    /// 旗。
    pub(super) flags: u32,
}

/// 区画を書いている途中。
struct Section {
    bytes: Vec<u8>,
    /// もう書いた文字列。
    names: Vec<(Vec<u8>, u32)>,
    /// もう書いた型の記録。
    kinds: Vec<(bool, Type, u32)>,
    /// もう書いた、構造体の成分の並び。
    tables: Vec<(Vec<[u32; 3]>, u32)>,
    /// 5 以上か。
    modern: bool,
    /// 指定の無い行列を横に置く。
    row: bool,
}

impl Section {
    /// 今の位置。
    ///
    /// # 契約
    /// - 後: 今の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> u32)]
    fn at(&self) -> u32 {
        short(self.bytes.len())
    }

    /// 語を足す。
    ///
    /// # 契約
    /// - 後: 語を足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> ())]
    fn words(&mut self, words: &[u32]) {
        self.bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    }

    /// 4 バイトに揃える。
    ///
    /// # 契約
    /// - 後: 4 バイトに揃える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    fn rounded_up(&mut self) {
        while self.bytes.len() & 3 != 0 {
            self.bytes.push(0xab);
        }
    }

    /// 位置 `at` の語を `word` にする。
    ///
    /// # 契約
    /// - 後: 位置 `at` の語を `word` にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> ())]
    fn patch(&mut self, at: u32, word: u32) {
        let from = host_len(at);
        for (to, byte) in self.bytes.iter_mut().skip(from).zip(word.to_le_bytes()) {
            *to = byte;
        }
    }

    /// 文字列の位置。
    ///
    /// # 契約
    /// - 後: 文字列の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> u32)]
    fn spelling(&mut self, text: &[u8]) -> u32 {
        if let Some((_, at)) = self.names.iter().find(|own| own.0 == text) {
            return *at;
        }
        let at = self.at();
        self.bytes.extend(text);
        self.bytes.push(0);
        self.names.push((text.to_vec(), at));
        at
    }

    /// 使い回せる、書いた型の記録の位置。
    ///
    /// # 契約
    /// - 拒む: 並びの型と、書いていない型は `None`
    /// - 後: 書いた記録の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Type, bool) -> Option<u32>)]
    fn known(&self, kind: &Type, inner: bool) -> Option<u32> {
        if kind.as_array().is_some() {
            return None;
        }
        for (within, own, at) in &self.kinds {
            if *within == inner && own == kind && own.uniform == kind.uniform && own.label == kind.label {
                return Some(*at);
            }
        }
        None
    }

    /// 並びでない型 `element` の、記録の種類・要素の番号・行の数・列の数・名前。
    ///
    /// # 契約
    /// - 後: 型 `element` の、記録の種類・要素の番号・行の数・列の数・名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Type) -> (u32, u32, u32, u32, Vec<u8>))]
    fn outline(&self, element: &Type) -> (u32, u32, u32, u32, Vec<u8>) {
        match &element.kind {
            Kind::Struct(own) => {
                let scalars = short(layout::count(element));
                let scalar = own.word != "interface";
                (if scalar { 5 } else { 6 }, 0, 1, scalars, if own.name.is_empty() { b"<unnamed>".to_vec() } else { own.name.clone() })
            }
            Kind::Number(number) => {
                let (class, rows, columns) = match number.shape {
                    Shape::One => (0, 1, 1),
                    Shape::Vector(count) => (1, 1, u32::from(count)),
                    Shape::Matrix(rows, columns) => {
                        (if layout::rows_first(*number, self.row) { 2 } else { 3 }, u32::from(rows), u32::from(columns))
                    }
                };
                let single = number.scalar == Scalar::Uint && number.shape == Shape::One;
                (class, code(number.scalar), rows, columns, if single { b"dword".to_vec() } else { element_name(element) })
            }
            Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Array(..) => (0, 0, 0, 0, Vec::new()),
        }
    }

    /// 成員の表 `parts` の位置。同じ表があれば使い回す。
    ///
    /// # 契約
    /// - 後: 成員の表 `parts` の位置。同じ表があれば使い回す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[[u32; 3]]) -> u32)]
    fn tabled(&mut self, parts: &[[u32; 3]]) -> u32 {
        if let Some((_, at)) = self.tables.iter().find(|own| own.0 == parts) {
            return *at;
        }
        self.rounded_up();
        let at = self.at();
        for part in parts {
            self.words(part);
        }
        self.tables.push((parts.to_vec(), at));
        at
    }
}

/// 型の名前。
///
/// # 契約
/// - 後: 型の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type) -> Vec<u8>)]
fn element_name(kind: &Type) -> Vec<u8> {
    let mut own = kind.clone();
    if let Kind::Number(number) = &mut own.kind {
        number.major = Major::Free;
    }
    Type { constant: false, uniform: false, label: Label::Own, ..own }.to_string().into_bytes()
}

/// 元の型の番号 (D3D_SHADER_VARIABLE_TYPE)。
///
/// # 契約
/// - 後: 元の型の番号 (D3D_SHADER_VARIABLE_TYPE) @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Scalar) -> u32)]
const fn code(scalar: Scalar) -> u32 {
    match scalar {
        Scalar::Bool => 1,
        Scalar::Int => 2,
        Scalar::Half | Scalar::Float => 3,
        Scalar::Uint => 19,
        Scalar::Double => 39,
        Scalar::Min16Float => 53,
        Scalar::Min10Float => 54,
        Scalar::Min16Int => 55,
        Scalar::Min12Int => 56,
        Scalar::Min16Uint => 57,
    }
}

/// 資源の区画の中身。
///
/// # 契約
/// - 後: 資源の区画の中身 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32, bool, u32, bool, &[Binding], &[Buffer]) -> Vec<u8>)]
pub(super) fn section(version: u32, modern: bool, flags: u32, row: bool, bindings: &[Binding], buffers: &[Buffer]) -> Vec<u8> {
    let mut own = Section { bytes: Vec::new(), names: Vec::new(), kinds: Vec::new(), tables: Vec::new(), modern, row };
    let head: u32 = if modern { 60 } else { 28 };
    let count = |length: usize| short(length);
    own.words(&[count(buffers.len()), 0, count(bindings.len()), head, version, flags, 0]);
    if modern {
        own.words(&[0x3131_4452, 60, 24, 32, 40, 36, 12, 0]);
    }
    for binding in bindings {
        own.words(&[0, binding.kind, binding.returns, binding.dimension, binding.samples, binding.slot, binding.count, binding.flags]);
    }
    for (at, binding) in bindings.iter().enumerate() {
        let name = own.spelling(&binding.name);
        own.patch(head.saturating_add(count(at).saturating_mul(32)), name);
    }
    if !buffers.is_empty() {
        own.rounded_up();
        let table = own.at();
        own.patch(4, table);
        for buffer in buffers {
            let name = own.spelling(&buffer.name);
            own.words(&[name, count(buffer.entries.len()), 0, layout::round(buffer.size), 0, u32::from(buffer.texture)]);
        }
        for (at, buffer) in buffers.iter().enumerate() {
            let entries = own.entries(buffer);
            own.patch(table.saturating_add(count(at).saturating_mul(24)).saturating_add(8), entries);
        }
    }
    let creator = own.at();
    own.patch(24, creator);
    own.bytes.extend(b"Microsoft (R) HLSL Shader Compiler 10.1\0");
    own.rounded_up();
    own.bytes
}

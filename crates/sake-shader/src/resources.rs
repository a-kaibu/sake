//! 反映の情報の区画 (RDEF) から、定数バッファ・変数・型・割り当てを読む。
//!
//! 頭は「定数バッファの数と表、割り当ての数と表、版、旗、作り手の名前」で、版 5.0 からは型と変数の記録が長くなり、頭の 15 語目に
//! インターフェイスの数が付く。5.1 からは割り当ての記録に空間と番号が付く。

use sake_save::Save;
use super::body::{Body, Place};
mod reading;
pub use reading::{read_binding, read_resources};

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
    pub place: Place,
    /// 終わりの 0 の前までの文字。
    pub text: Vec<u8>,
}

/// 定数バッファ。
#[derive(Clone, Debug, Save)]
pub struct Buffer {
    /// 名前。
    pub name: Name,
    /// 種類 (D3D_CBUFFER_TYPE)。
    pub kind: u32,
    /// 大きさ。
    pub size: u32,
    /// 旗。
    pub flags: u32,
    /// 変数の数。
    pub count: u32,
    /// 変数の番号。
    pub variables: core::ops::Range<usize>,
}

/// 変数。
#[derive(Clone, Debug, Save)]
pub struct Variable {
    /// 名前。
    pub name: Name,
    /// 定数バッファの番号。
    pub buffer: usize,
    /// 定数バッファの中の位置。
    pub start: u32,
    /// 大きさ。
    pub size: u32,
    /// 旗。
    pub flags: u32,
    /// 初期値。
    pub initial: Option<Place>,
    /// 使うテクスチャとサンプラーの始まりと数 (5.0 より前は決まった値)。
    pub uses: [u32; 4],
    /// 型の番号。
    pub kind: usize,
    /// インターフェイスの番号の始まり (インターフェイスの変数でなければ無い)。
    pub slot: Option<u32>,
}

/// 型。同じ記録を指す型も、使われる所ごとに別の番号になる。
#[derive(Clone, Debug, Save)]
pub struct Type {
    /// 区画の中の記録の位置。型が同じかはこれで決まる。
    pub at: u32,
    /// 種類・要素の型・行・列・配列の長さ・持つ変数の数。
    pub shape: [u32; 6],
    /// 持ち主の中の位置。
    pub offset: u32,
    /// 名前 (5.0 より前は無い)。
    pub name: Option<Name>,
    /// 持つ変数の名前と型の番号。
    pub members: Vec<(Name, usize)>,
    /// 配列や変数の元のインターフェイスの型の番号。
    pub under: Option<usize>,
    /// 基のクラスの型の番号。
    pub base: Option<usize>,
    /// 実装するインターフェイスの数。
    pub interface_count: u32,
    /// 実装するインターフェイスの型の番号。
    pub interfaces: Vec<usize>,
}

/// 割り当て。
#[derive(Clone, Debug, Save)]
pub struct Binding {
    /// 名前。
    pub name: Name,
    /// 種類・始まり・数・旗・返す型・次元・標本の数。
    pub shape: [u32; 7],
    /// 空間と番号 (Direct3D 12 の答えにだけ載る)。
    pub space: [u32; 2],
}

/// 反映の情報。
#[derive(Clone, Debug, Default, Save)]
pub struct Resources {
    /// 作り手の名前の位置。
    pub creator: Option<Place>,
    /// 翻訳したときの旗。
    pub flags: u32,
    /// 定数バッファ。
    pub buffers: Vec<Buffer>,
    /// 変数。
    pub variables: Vec<Variable>,
    /// 型。
    pub types: Vec<Type>,
    /// 割り当て。
    pub bindings: Vec<Binding>,
    /// インターフェイスの数。
    pub slots: u32,
}

/// `at` の名前。
///
/// # 契約
/// - 拒む: 区画の外か、終わりの 0 が無ければ `None`
/// - 後: 位置と文字 @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[must_use]
pub fn name(body: &Body<'_>, at: u32) -> Option<Name> {
    Some(Name { place: body.place(at)?, text: body.text(at)?.to_vec() })
}

/// 語 `word` の下と上の 16 ビット。
///
/// # 契約
/// - 後: 下と上の 16 ビット @test(sake::guests d3dreflect::the_default_host_matches_windows)
const fn halves(word: u32) -> [u32; 2] {
    [word & 0xFFFF, word >> 16]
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
    #[must_use]
    pub fn descends(&self, kind: usize, wanted: u32) -> bool {
        self.lineage(kind, |one| one.at == wanted)
    }

    /// 型 `kind` が、記録 `wanted` のインターフェイスを実装するか。
    ///
    /// # 契約
    /// - 後: 自分か基のクラスのどれかの、実装するインターフェイスの記録が `wanted` なら真 @kani(d3dcompiler_type_relations) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    #[must_use]
    pub fn implements(&self, kind: usize, wanted: u32) -> bool {
        self.lineage(kind, |one| one.interfaces.iter().any(|&number| self.types.get(number).is_some_and(|face| face.at == wanted)))
    }
}

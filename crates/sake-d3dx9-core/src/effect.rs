//! コンパイル済みの効果 (D3DXCreateEffect の 2 進の形) の読み方と、ID3DXEffect の問い合わせ (guest/d3dxfx.golden)。
//!
//! 読むのは [`parse`]、名前と番号の引き方は [`lookup`]、ゲストに置く文字列と答えの語は [`image`]、関数の処理は [`operation`]。

pub mod apply;
pub mod expression;
pub mod image;
pub mod inherit;
pub mod lookup;
pub mod operation;
pub mod parse;
mod raw;
mod usage;
pub mod values;
pub mod written;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;

use sake_save::Save;

/// D3DXPARAMETER_CLASS の D3DXPC_OBJECT。
pub const CLASS_OBJECT: u32 = 4;
/// D3DXPARAMETER_CLASS の D3DXPC_STRUCT。
pub const CLASS_STRUCT: u32 = 5;
/// 注釈の旗 D3DX_PARAMETER_ANNOTATION。
pub const ANNOTATION_FLAG: u32 = 4;

/// 引数、要素、構造体の欄、注釈の一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Parameter {
    /// 名前 (NUL を含まない)。
    pub name: Vec<u8>,
    /// 意味の名前。
    pub semantic: Vec<u8>,
    /// D3DXPARAMETER_CLASS。
    pub class: u32,
    /// D3DXPARAMETER_TYPE。
    pub kind: u32,
    /// 行。
    pub rows: u32,
    /// 列。
    pub columns: u32,
    /// 配列の要素の数 (配列でなければ 0)。
    pub elements: u32,
    /// 構造体の欄の数。
    pub members: u32,
    /// 旗。
    pub flags: u32,
    /// バイト数。
    pub bytes: u32,
    /// 配列の要素か構造体の欄。
    pub children: Vec<u32>,
    /// 注釈。
    pub annotations: Vec<u32>,
    /// 値の語の、[`Table::values`] の中の始まり。
    pub at: u32,
    /// サンプラーの状態。
    pub states: Vec<State>,
}

/// パスかサンプラーの状態一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct State {
    /// 操作の番号 (効果の 2 進の形の状態の表の番号)。
    pub operation: u32,
    /// 段、サンプラー、ライト、定数の場所などの添字。
    pub index: u32,
    /// 値を持つ引数の番号。
    pub value: u32,
    /// 値の出どころ。
    pub source: Source,
}

/// 状態の値の出どころ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Source {
    /// 状態が自分で持つ値。
    #[default]
    Own,
    /// ほかの引数の値。
    Parameter(u32),
    /// 式 (FXLC) の結果。
    Expression(Vec<u8>),
    /// 式の添字で選ぶ配列の要素。
    Selector(Vec<u8>),
}

/// パスが装置に渡すシェーダー。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub enum Shader {
    /// 無い (状態が無いか NULL)。
    #[default]
    Null,
    /// 効果の中のシェーダーの番号 ([`Table::shaders`])。
    Code(u32),
    /// 式や配列の添字で決まる。
    Computed,
}

/// パス。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Pass {
    /// 名前。
    pub name: Vec<u8>,
    /// 注釈。
    pub annotations: Vec<u32>,
    /// 頂点シェーダー。
    pub vertex: Shader,
    /// 画素シェーダー。
    pub pixel: Shader,
    /// 状態 (宣言の順)。
    pub states: Vec<State>,
}

/// テクニック。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Technique {
    /// 名前。
    pub name: Vec<u8>,
    /// 注釈。
    pub annotations: Vec<u32>,
    /// パス。
    pub passes: Vec<Pass>,
}

/// 装置に作らせるシェーダー一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Compiled {
    /// 頂点シェーダーか (そうでなければ画素シェーダー)。
    pub vertex: bool,
    /// コード。
    pub code: Vec<u8>,
}

/// 読んだ効果。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Table {
    /// 引数の全て (注釈と欄を含む)。
    pub parameters: Vec<Parameter>,
    /// 一番上の引数。
    pub top: Vec<u32>,
    /// テクニック。
    pub techniques: Vec<Technique>,
    /// シェーダー (読み戻しと Release の順)。
    pub shaders: Vec<Compiled>,
    /// 引数の初めの値の語 (一番上の引数と注釈の順)。
    pub values: Vec<u32>,
    /// 文字列の引数の番号と、初めの中身。
    pub texts: Vec<(u32, Vec<u8>)>,
    /// シェーダー一つの引数の番号と、[`Table::shaders`] の中の番号 (NULL の引数は無い)。
    pub bound: Vec<(u32, u32)>,
    /// [`Table::shaders`] の番号を、装置に作らせる順に並べたもの。
    pub creation: Vec<u32>,
}

/// ゲストに置いた一つの効果。
#[derive(Debug, Default, Save)]
pub struct Effect {
    /// SetRawValue で書いたオブジェクトの引数 (実機はその後の使い方で落ちる)。
    pub overwritten: sake_ordered::BTreeSet<u32>,
    /// 中身。
    pub table: Table,
    /// 文字列とシェーダーのコードを置いたブロック。
    pub block: u32,
    /// [`Self::block`] の中の場所。
    pub image: image::Offsets,
    /// ハンドルの番地を取るブロック。
    pub handles: u32,
    /// 装置。
    pub device: u32,
    /// 参照の数。
    pub references: u32,
    /// 装置が作ったシェーダー ([`Table::shaders`] の順)。
    pub created: Vec<u32>,
    /// 引数の今の値の語 ([`Table::values`] の並び)。
    pub values: written::Values,
    /// 選んでいるテクニックの番号。
    pub technique: u32,
    /// SetString の写しを置いた番地 (値の語の場所ごと)。
    pub copies: BTreeMap<u32, u32>,
    /// Begin の後の状態。
    pub run: operation::run::Run,
    /// テクニックごとの、状態のブロックが覚える範囲。
    pub coverage: BTreeMap<u32, operation::saving::Coverage>,
    /// 持っている状態のブロックの番地。
    pub blocks: BTreeMap<operation::saving::Slot, u32>,
    /// 確かめている途中のテクニック。
    pub validation: Option<operation::validate::Validation>,
    /// 確かめる前に置く頂点の宣言。
    pub probe: Option<u32>,
    /// パスに合わせて作った頂点の宣言。
    pub declared: Option<u32>,
    /// パラメーターブロック (作った順)。
    pub parameter_blocks: Vec<operation::block::Block>,
    /// 複製を作れるか。
    pub cloning: operation::clone::Cloning,
    /// 状態マネージャー (0 は無い)。
    pub manager: u32,
    /// 呼ぶもの (次に呼ぶ順の逆)。
    pub script: Vec<operation::script::Item>,
}

/// 効果の全て。
#[derive(Debug, Default, Save)]
pub struct Effects {
    /// オブジェクトの番地ごと。
    pub each: BTreeMap<u32, Effect>,
    /// 最後に作ったもの。
    pub newest: u32,
    /// 作ったパラメーターブロックの数 (ハンドルを使い回さない)。
    pub blocks_made: u32,
    /// 別の効果の引数を書いている間の借り (一つの呼び出しの中だけ)。
    pub borrowed: Vec<operation::Borrowed>,
}

impl Effects {
    /// `object` を効果として覚える。
    ///
    /// @test(sake::guests d3dxfx::the_default_host_matches_windows)
    pub fn adopt(&mut self, object: ComObject, effect: Effect) {
        self.newest = object.0;
        self.each.insert(object.0, effect);
    }
}

use sake_winapi::args::ComObject;

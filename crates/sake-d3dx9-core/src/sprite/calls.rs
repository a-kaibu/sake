//! 装置とその作ったものへの呼び出し一つと、戻った後にすること。

pub mod begin;
pub mod flush;
pub mod lifetime;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::Sprite;

/// 呼ぶ相手。番地は呼ぶ時のスプライトから決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// IDirect3DDevice9。
    #[save(1)]
    Device,
    /// IDirect3D9。
    #[save(2)]
    Factory,
    /// 描く先の面。
    #[save(3)]
    Surface,
    /// 頂点の宣言。
    #[save(4)]
    Declaration,
    /// 頂点の番号のバッファ。
    #[save(5)]
    Indices,
    /// 頂点のバッファ。
    #[save(6)]
    Vertices,
    /// 作った順の状態ブロック。
    #[save(7)]
    Block(#[save(1)] u32),
    /// 番地の決まったオブジェクト。
    #[save(8)]
    At(#[save(1)] u32),
}

impl Object {
    /// `sprite` の覚えている番地。
    #[must_use]
    pub fn address(self, sprite: &Sprite) -> u32 {
        let block = |number: u32| sprite.resources.blocks.get(sake_num::host_len(number)).copied().absent(Absent::NotFound, 0);
        match self {
            Self::Device => sprite.device,
            Self::Factory => sprite.factory,
            Self::Surface => sprite.surface,
            Self::Declaration => sprite.declaration,
            Self::Indices => sprite.resources.indices,
            Self::Vertices => sprite.resources.vertices,
            Self::Block(number) => block(number),
            Self::At(address) => address,
        }
    }
}

/// 呼び出しの引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Argument {
    /// 値。
    #[save(1)]
    Value(#[save(1)] u32),
    /// スタックに置く中身。引数はその番地で、戻ったら読み戻す。
    #[save(2)]
    Block(#[save(1)] Vec<u8>),
    /// 相手の番地。
    #[save(3)]
    Of(#[save(1)] Object),
}

/// 呼び出しが戻った後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 次へ進むだけ。
    #[save(1)]
    Nothing,
    /// 返した IDirect3D9 を覚える。
    #[save(2)]
    Factory,
    /// 返した頂点の宣言を覚える。
    #[save(3)]
    Declaration,
    /// 返した能力を覚える。
    #[save(4)]
    Caps,
    /// 装置を作ったときの値を覚える。
    #[save(5)]
    Creation,
    /// 返した描く先の面を覚える。
    #[save(6)]
    Target,
    /// 描く先の形式を覚える。
    #[save(7)]
    TargetFormat,
    /// 画面の形式を覚えて、描く先の形式を使えるかを聞く。
    #[save(8)]
    DisplayFormat,
    /// 作ったスプライトの番地を出力先に書く。
    #[save(9)]
    Publish(#[save(1)] u32),
    /// 装置の番地を出力先に書く。
    #[save(10)]
    GiveDevice(#[save(1)] u32),
    /// 作った頂点の番号のバッファを覚える。
    #[save(11)]
    IndexBuffer,
    /// ロックした所に番号を書く。
    #[save(12)]
    IndexLocked,
    /// 作った頂点のバッファを覚える。失敗は Begin の答え。
    #[save(13)]
    VertexBuffer,
    /// 記録した状態ブロックを覚える。
    #[save(14)]
    Recorded,
    /// ビューポートの画素の座標の射影を置く。
    #[save(15)]
    Viewport,
    /// ロックしたバッファの先頭から `offset` バイト先に頂点を書く。
    #[save(16)]
    VertexLocked {
        /// 先頭からのバイト数。
        #[save(1)]
        offset: u32,
        /// 頂点。
        #[save(2)]
        bytes: Vec<u8>,
    },
    /// テクスチャの大きさを、最後に積んだものに覚える。
    #[save(17)]
    TextureSize(#[save(1)] u32),
}

/// 呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Item {
    /// 相手。
    #[save(1)]
    pub object: Object,
    /// 仮想関数の表の欄。
    #[save(2)]
    pub slot: u32,
    /// 引数。
    #[save(3)]
    pub args: Vec<Argument>,
    /// 戻った後。
    #[save(4)]
    pub after: After,
}

impl Item {
    /// 引数が値だけの呼び出し。
    #[must_use]
    pub fn values(object: Object, slot: u32, values: &[u32]) -> Self {
        Self { object, slot, args: values.iter().copied().map(Argument::Value).collect(), after: After::Nothing }
    }

    /// 戻った後に `after` をする呼び出し。
    #[must_use]
    pub const fn then(object: Object, slot: u32, args: Vec<Argument>, after: After) -> Self {
        Self { object, slot, args, after }
    }
}

/// 語の並びのゲストのバイト列。
#[must_use]
pub fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// IUnknown::AddRef と Release の欄。
pub const ADD_REF: u32 = 1;
/// IUnknown::Release の欄。
pub const RELEASE: u32 = 2;

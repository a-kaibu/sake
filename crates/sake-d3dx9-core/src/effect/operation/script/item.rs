//! 呼ぶもの一つと、戻りで番地を受け取るもの。

use sake_save::Save;

use crate::effect::apply::calls::Call;
use crate::effect::operation::lost::Holder;
use crate::effect::operation::saving::{Action, Slot};
use crate::effect::operation::validate::{Check, Declared};

/// 読み戻すシェーダー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Read {
    /// この効果が作ったもの。
    Own(u32),
    /// 複製の元の効果のもの。
    Lent {
        /// [`crate::effect::Table::shaders`] の中の番号。
        index: u32,
        /// シェーダー。
        object: u32,
    },
}

/// 呼ぶもの一つ。番号は [`crate::effect::Table::shaders`] の中の場所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Item {
    /// 装置の AddRef。
    AddRef,
    /// 装置の Release。
    Release,
    /// シェーダーを作る。
    Create(u32),
    /// GetFunction で大きさを聞く。
    FunctionSize(Read),
    /// GetDevice。
    Device(Read),
    /// GetFunction で中身を読む。
    Function(Read),
    /// シェーダーの Release。
    Drop(u32),
    /// 番地のオブジェクトの AddRef。
    Hold(u32),
    /// 番地のオブジェクトの Release。
    Unhold(u32),
    /// 状態を装置に渡す (状態のブロックを作る時など)。
    Apply(Call),
    /// パスの状態を、状態マネージャーがあればそれに、無ければ装置に渡す。
    Pass(Call),
    /// BeginStateBlock。
    BeginRecord,
    /// 残りの組を記録している中の BeginStateBlock。失敗する装置では [`Item::Nested`] までを捨てる。
    Nest,
    /// [`Item::Nest`] の始めた呼び出しの終わり。
    Nested,
    /// 場所の覚えているブロックを、作り直す前の古いブロックにする。
    Retire(Slot),
    /// EndStateBlock。作ったブロックを場所に置く。
    EndRecord(Slot),
    /// 場所のブロックの方法。
    Block(Slot, Action),
    /// テクニックを確かめる時の呼び出しと手順。
    Check(Check),
    /// テクスチャの GetLevelDesc を聞き、D3DPOOL_DEFAULT なら手放す。
    Inspect {
        /// 参照を持つ場所。
        holder: Holder,
        /// テクスチャ。
        object: u32,
    },
    /// 文字列の写しを値の語に置く。
    Keep {
        /// 写しを持つ効果 (`None` は呼ぶものを並べた効果)。
        on: Option<u32>,
        /// 値の語の場所。
        at: u32,
        /// NUL を除く中身。
        text: Vec<u8>,
    },
}

/// 戻りで番地を受け取るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Made {
    /// シェーダー ([`crate::effect::Table::shaders`] の中の番号)。
    Shader(u32),
    /// 状態のブロック。
    Block(Slot),
    /// 頂点の宣言。
    Declaration(Declared),
    /// 失敗を見る呼び出し。
    Checked,
    /// 状態マネージャーの呼び出し。
    Managed,
    /// 記録の中の BeginStateBlock。
    Nest,
    /// テクスチャの GetLevelDesc。
    Inspected {
        /// 参照を持つ場所。
        holder: Holder,
        /// テクスチャ。
        object: u32,
    },
}

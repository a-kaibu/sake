//! 対象の CPU が持つ作用と、その書き方。

use sake_ssa::ir::vector::Packed;
use sake_ssa::ir::{V128, Value};
use sake_ssa::isa::Isa;

/// 作用の、Wasm にするときの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// `size` だけ読む (上は 0)。値を返す。
    Load {
        /// 大きさ。
        size: Size,
        /// 番地。
        addr: Value,
    },
    /// 16 バイト読む。128 ビットの値を返す。
    LoadVector {
        /// 番地。
        addr: Value,
    },
    /// 一度に書く。
    Store {
        /// 番地。
        addr: Value,
        /// 値。
        data: Data,
        /// あれば、0 でないときだけ書く (書かないときは、書ける番地かも確かめない)。
        when: Option<Value>,
    },
    /// 0 でなければ命令は完了しない。
    Leave {
        /// 条件。
        when: Value,
    },
}

/// 一度に書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// 値の下位の、大きさの分。
    One(Size, Value),
    /// 続く 8 バイト二つ (番地の小さい側から)。全てを書くか、何も書かない。
    Two([Value; 2]),
    /// 128 ビットの値。
    Vector(V128),
    /// 続く 128 ビットの値二つ (番地の小さい側から)。全てを書くか、何も書かない。
    Pair([V128; 2]),
    /// 0 を 64 バイト。番地は 64 の倍数なので、頁を跨がない。
    Zeros,
}

/// 一つの値の読み書きの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
}

impl Size {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 のどれか @flux @test(x64_modules_run_the_same_as_the_reference)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 1 || v == 2 || v == 4 || v == 8})]
    pub const fn bytes(self) -> u32 {
        match self {
            Size::B1 => 1,
            Size::B2 => 2,
            Size::B4 => 4,
            Size::B8 => 8,
        }
    }
}

/// Wasm にできる 64 ビットの CPU (一語は 64 ビット。[`module`] がコンパイルのときに確かめる)。
pub trait Target: Isa {
    /// 命令の後の状態のうち、フラグと次の番地の他の (入口の状態, 値) の列。
    type Outs: Iterator<Item = (Self::Input, Value)>;
    /// 一語の入口の状態の欄の数。一語の欄は初めに並ぶ。
    const WORDS: u32;
    /// 入口の状態の欄の数 ([`Target::slot`] の値の上限)。128 ビットの入口の状態は続く欄を二つ使う。
    const SLOTS: u32;
    /// 番地の上の 8 ビット (札) を、CPU が読み書きの番地に使わないか。使わないなら、頁の表に無い番地は札を除いて import へ渡す。
    const TAGS: bool;
    /// 入口の状態 `input` を置く、状態の記憶の欄の番号 ([`abi::slot`])。128 ビットなら二つのうちの初めのもの。
    ///
    /// # 契約
    /// - 後: 入口の状態ごとに違う、[`Target::SLOTS`] 未満 (一語なら [`Target::WORDS`] 未満) の番号 @test(x64_modules_run_the_same_as_the_reference)
    fn slot(input: Self::Input) -> u32;
    /// 命令の後の状態の、フラグと次の番地の他の値。
    ///
    /// # 契約
    /// - 後: 命令が変えうる入口の状態ごとに一度ずつ、その値 @test(x64_modules_run_the_same_as_the_reference)
    fn outs(state: Self::State) -> Self::Outs;
    /// 作用の形。
    ///
    /// # 契約
    /// - 後: `effect` と同じ意味の [`Act`] @test(x64_modules_run_the_same_as_the_reference)
    fn act(effect: Self::Effect) -> Act;
    /// 128 ビットの値の演算の形。
    ///
    /// # 契約
    /// - 後: `op` と同じ演算 @test(every_vector_operation_runs_the_same_in_wasm)
    fn packed(op: Self::Lanes) -> Packed;
}

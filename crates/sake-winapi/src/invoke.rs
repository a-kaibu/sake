//! ゲストの関数を呼ぶ頼み。関数の番地を受け取る API (cabinet の pfnalloc・pfnread など) が、呼んで戻りを受け取る。

use crate::step::Ask;

/// ゲストの関数の引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    /// 値。
    Value(u32),
    /// 番地の幅の値 (LPARAM など)。32 ビットの関数へは下の 32 ビットに収まる値だけを渡せる。
    LongPtr(u64),
    /// スタックに置く中身。引数はそのアドレスで、戻った後の中身を読み戻す。形は 32bit と x64 で同じ (文字列や、番地を持たない構造体)。
    Block(Vec<u8>),
}

/// ゲストの関数 `target` を `args` で呼ぶ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoke {
    /// 呼ぶ関数の番地。
    pub target: u32,
    /// 引数 (左から)。
    pub args: Vec<Argument>,
}

/// 呼んだ関数の戻り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returned {
    /// 戻り値。
    pub value: u32,
    /// [`Argument::Block`] で渡した中身を、引数の順に読み戻したもの。
    pub blocks: Vec<Vec<u8>>,
}

/// 呼んだスレッドの最後のエラーを `error` (番号) にしてから (`None` なら変えずに)、ゲストの関数を呼ぶ頼み。呼び返しの前に
/// 最後のエラーを変える API が使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reporting {
    /// 呼ぶ前に置く最後のエラーの番号。
    pub error: Option<u32>,
    /// 呼ぶ関数。
    pub invoke: Invoke,
}

impl Ask for Reporting {
    type Reply = Returned;
}

impl Ask for Invoke {
    type Reply = Returned;
}

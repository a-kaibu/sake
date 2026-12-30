//! ゲストの関数を呼ぶ頼み。関数の番地を受け取る API (cabinet の pfnalloc・pfnread など) が、呼んで戻りを受け取る。

use crate::step::Ask;

/// ゲストの関数の引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Argument {
    /// 値。
    Value(u32),
    /// スタックに置く中身。引数はそのアドレスで、戻った後の中身を読み戻す。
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

impl Ask for Invoke {
    type Reply = Returned;
}

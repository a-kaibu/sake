//! 実行する形の命令。

use sake_save::Save;

use super::*;

/// 命令。飛び先は命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Step {
    /// 引数一つ。
    #[save(1)]
    One(#[save(1)] Unary, #[save(2)] Write, #[save(3)] Read),
    /// 引数二つ。
    #[save(2)]
    Two(#[save(1)] Binary, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 積に足す。
    #[save(3)]
    Mad(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 一つ目が 0 でなければ二つ目、0 なら三つ目。
    #[save(4)]
    Choose(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 初めの幾つかの要素の内積。
    #[save(5)]
    Dot(#[save(1)] usize, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 標本。
    #[save(6)]
    Sample(#[save(1)] Sample),
    /// 条件の真偽が合わない画素を捨てる印 (0 でないと捨てるなら真)。
    #[save(7)]
    Discard(#[save(1)] bool, #[save(2)] Read),
    /// 条件が合う画素だけ続ける。合う画素が無ければ飛ぶ。
    #[save(8)]
    If(#[save(1)] bool, #[save(2)] Read, #[save(3)] usize),
    /// 残りの画素に替わる。無ければ飛ぶ。
    #[save(9)]
    Else(#[save(1)] usize),
    /// 条件の終わり。
    #[save(10)]
    EndIf,
    /// 繰り返しの初め。
    #[save(11)]
    Loop,
    /// 条件が合う画素は繰り返しから出る。
    #[save(12)]
    Leave(#[save(1)] bool, #[save(2)] Read),
    /// 続ける画素があれば初めへ飛ぶ。
    #[save(13)]
    EndLoop(#[save(1)] usize),
    /// 終わり。
    #[save(14)]
    Return,
    /// 整数の積に足す (下の 32 ビット。符号の有無で同じ)。
    #[save(15)]
    IntMad(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read),
    /// 整数の積の上の 32 ビットと下の 32 ビット。一つ目が真なら符号がある。
    #[save(16)]
    Product(#[save(1)] bool, #[save(2)] Write, #[save(3)] Write, #[save(4)] Read, #[save(5)] Read),
    /// 符号の無い整数の商と余り。0 で割ると両方とも全てのビットが 1。
    #[save(17)]
    Quotient(#[save(1)] Write, #[save(2)] Write, #[save(3)] Read, #[save(4)] Read),
    /// 型のある順番の無い見え方の口の、番地の要素へ値を書く (store_uav_typed)。
    #[save(18)]
    Store(#[save(1)] usize, #[save(2)] Read, #[save(3)] Read),
    /// バッファの構造の番号とその中の位置から語を読み、並べ替えて書く。
    #[save(19)]
    Load(#[save(1)] Write, #[save(2)] Source, #[save(3)] Read, #[save(4)] Read, #[save(5)] [usize; PARTS]),
    /// バッファの構造の番号とその中の位置へ、値の初めから数だけの語を書く。
    #[save(20)]
    Poke(#[save(1)] Source, #[save(2)] usize, #[save(3)] Read, #[save(4)] Read, #[save(5)] Read),
    /// 型のあるバッファの要素を読み、並べ替えて書く。
    #[save(21)]
    Fetch(#[save(1)] Write, #[save(2)] Source, #[save(3)] Read, #[save(4)] [usize; PARTS]),
    /// 口の隠れた数えを一つ足して前の値を書くか、一つ引いて後の値を書く。
    #[save(22)]
    Count(#[save(1)] Write, #[save(2)] u32, #[save(3)] bool),
    /// 組の全ての糸がここに着くまで待つ。
    #[save(23)]
    Meet,
    /// 語を読み、演算した値を書く (他の糸は間に入らない)。前の値を `to` に書き、番地は構造の番号と中の位置。
    #[save(24)]
    Atomic(#[save(1)] Atomic, #[save(2)] Option<Write>, #[save(3)] Source, #[save(4)] [Read; 2], #[save(5)] Option<Read>, #[save(6)] Read),
    /// 三つ目の値の下の一つ目の幅のビットを、四つ目の値の二つ目の位置から入れる。
    #[save(25)]
    Insert(#[save(1)] Write, #[save(2)] Read, #[save(3)] Read, #[save(4)] Read, #[save(5)] Read),
}

//! 実行する形の命令。

use sake_save::Save;

use super::*;

/// 画素が出る先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Exit {
    /// 一番内側の繰り返しの後へ (`break`)。
    Loop,
    /// 一番内側の繰り返しの次の回へ (`continue`)。
    Round,
    /// シェーダーの終わりへ (条件や繰り返しの中の `ret`)。
    Shader,
}

/// 命令。飛び先は命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::shading) enum Step {
    /// 引数一つ。
    One(Unary, Write, Read),
    /// 引数二つ。
    Two(Binary, Write, Read, Read),
    /// 積に足す。
    Mad(Write, Read, Read, Read),
    /// 一つ目が 0 でなければ二つ目、0 なら三つ目。
    Choose(Write, Read, Read, Read),
    /// 初めの幾つかの要素の内積。
    Dot(usize, Write, Read, Read),
    /// 標本。
    Sample(Sample),
    /// 条件の真偽が合わない画素を捨てる印 (0 でないと捨てるなら真)。
    Discard(bool, Read),
    /// 条件が合う画素だけ続ける。合う画素が無ければ飛ぶ。
    If(bool, Read, usize),
    /// 残りの画素に替わる。無ければ飛ぶ。
    Else(usize),
    /// 条件の終わり。
    EndIf,
    /// 繰り返しの初め。
    Loop,
    /// 条件が合う画素は出る。条件が無ければ続いている全ての画素が出る。
    Leave(Exit, Option<(bool, Read)>),
    /// 続ける画素があれば初めへ飛ぶ。
    EndLoop(usize),
    /// 二つ目の引数の角の正弦を一つ目に、余弦を二つ目に書く。
    SinCos(Write, Write, Read),
    /// 終わり。
    Return,
    /// 整数の積に足す (下の 32 ビット。符号の有無で同じ)。
    IntMad(Write, Read, Read, Read),
    /// 整数の積の上の 32 ビットと下の 32 ビット。一つ目が真なら符号がある。
    Product(bool, Write, Write, Read, Read),
    /// 符号の無い整数の商と余り。0 で割ると両方とも全てのビットが 1。
    Quotient(Write, Write, Read, Read),
    /// 型のある順番の無い見え方の口の、番地の要素へ値を書く (store_uav_typed)。
    Store(usize, Read, Read),
    /// バッファの構造の番号とその中の位置から語を読み、並べ替えて書く。
    Load(Write, Source, Read, Read, [usize; PARTS]),
    /// バッファの構造の番号とその中の位置へ、値の初めから数だけの語を書く。
    Poke(Source, usize, Read, Read, Read),
    /// テクスチャのテクセルを読み、並べ替えて書く。
    Texel(TexelLoad),
    /// テクスチャの段の大きさと段の数を読み、並べ替えて書く (resinfo)。
    Size(SizeAsk),
    /// 隣り合う四つのテクセルの一つの要素を読み、並べ替えて書く。
    Gather(Gather),
    /// 型のあるバッファの要素を読み、並べ替えて書く。
    Fetch(Write, Source, Read, [usize; PARTS]),
    /// 口の隠れた数えを一つ足して前の値を書くか、一つ引いて後の値を書く。
    Count(Write, u32, bool),
    /// 口の要素の数を読んで書く (bufinfo)。
    Length(Write, Source),
    /// 組の全ての糸がここに着くまで待つ。
    Meet,
    /// 語を読み、演算した値を書く (他の糸は間に入らない)。前の値を `to` に書き、番地は構造の番号と中の位置。
    Atomic(Atomic, Option<Write>, Source, [Read; 2], Option<Read>, Read),
    /// 三つ目の値の下の一つ目の幅のビットを、四つ目の値の二つ目の位置から入れる。
    Insert(Write, Read, Read, Read, Read),
    /// 三つ目の値の、二つ目の位置から一つ目の幅のビットを取り出す (真なら符号を伸ばす)。
    Extract(bool, Write, Read, Read, Read),
}

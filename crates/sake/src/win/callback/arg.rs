//! ゲストの手続きの引数 ([`super`])。

use sake_save::Save;

/// 手続きの引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Arg {
    /// 値。
    Value(u32),
    /// 番地と同じ幅の値。32 ビットの手続きには下の 32 ビットを渡す。
    Pointer(u64),
    /// 倍精度の小数のビット列。32 ビットの手続きには下の語が先の二語、64 ビットの手続きには一つの引数で、初めの四つは XMM レジスタにも置く。
    Double(u64),
    /// スタックに置く中身。引数はそのアドレス。
    Block(Vec<u8>),
    /// スタックに置く、ポインタの欄の無い構造体 (どちらの幅でも同じ形)。引数はそのアドレス。ウィンドウのメッセージの LPARAM でない
    /// 呼び戻しに使う。
    Record(Vec<u8>),
    /// スタックに置く中身で、`pointer` バイト目の語に中身の `target` バイト目のアドレスを入れる
    /// (NCCALCSIZE_PARAMS の lppos のように、中身の中の別の構造を指す)。引数はそのアドレス。
    Linked {
        /// 中身。
        bytes: Vec<u8>,
        /// アドレスを入れる語の位置。
        pointer: usize,
        /// 指す先の位置。
        target: usize,
    },
    /// 呼ぶ関数の自分の枠のバイト数。引数ではなく、手続きに入ったときのスタックポインタをその分だけ下げる
    /// (書かずに残した所を読む手続きがあるので、深さが手続きの結果を変える)。
    Frame(u32),
    /// 引数ではなく、手続きに入ったときのスタックポインタから `far` バイト下と `near` バイト下の間を 0 で埋める (手続きの前に関数がそこを使って
    /// 残した 0)。
    Cleared {
        /// 遠い端までの距離。
        far: u32,
        /// 近い端までの距離。
        near: u32,
    },
    /// 番地の幅の符号つきの値 (LPARAM)。x64 の手続きへは符号を広げて渡し、その手続きの答え (LRESULT) が 32 ビットに収まるか確かめる。
    Signed(u32),
    /// x64 のプログラムが渡した値。64 ビットの手続きにはそのまま渡し、32 ビットの手続きには下の 32 ビットに収まる値だけを渡せる。
    Exact(u64),
    /// x64 のプログラムが渡した、幅で形の変わる物の番地。64 ビットの手続きには番地をそのまま渡し、32 ビットの手続きには `narrow` を
    /// スタックに置いた番地を渡す。`narrow` が無ければ 32 ビットの手続きには渡せない。
    Shaped {
        /// 64 ビットの番地。
        wide: u64,
        /// 32 ビットの形の中身。
        narrow: Option<Vec<u8>>,
    },
}

/// 手続きに渡す引数の並び。ウィンドウの手続きの四つの語は置き場を確保せずに持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Args {
    /// ウィンドウの手続きの hwnd・message・wParam ([`Arg::Value`]) と lParam ([`Arg::Signed`])。
    Window([u32; 4]),
    /// その他の引数 (左から)。
    Listed(Vec<Arg>),
}

impl Args {
    /// 引数を左からの並びにする。四つの語は `room` に書いて返す。
    ///
    /// # 契約
    /// - 後: [`Args::Window`] は三つの [`Arg::Value`] と一つの [`Arg::Signed`]、[`Args::Listed`] は持っている並び @test(a_window_call_lists_three_values_and_a_signed_word)
    pub fn listed<'a>(&'a self, room: &'a mut [Arg; 4]) -> &'a [Arg] {
        match self {
            Args::Window([hwnd, message, wparam, lparam]) => {
                *room = [Arg::Value(*hwnd), Arg::Value(*message), Arg::Value(*wparam), Arg::Signed(*lparam)];
                room
            }
            Args::Listed(args) => args,
        }
    }
}

impl From<Vec<Arg>> for Args {
    fn from(args: Vec<Arg>) -> Args {
        Args::Listed(args)
    }
}

impl FromIterator<Arg> for Args {
    fn from_iter<I: IntoIterator<Item = Arg>>(args: I) -> Args {
        Args::Listed(args.into_iter().collect())
    }
}

#[cfg(test)]
mod tests;

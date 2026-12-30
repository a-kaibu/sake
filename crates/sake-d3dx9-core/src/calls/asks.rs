//! d3dx9 の COM の物の処理が外に頼むこと。

use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Invoke, Reporting, Returned};
use sake_winapi::step::Ask;

use super::outside::Text;

/// 区画を作る物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// ID3DXMatrixStack。
    MatrixStack,
    /// ID3DXConstantTable。
    ConstantTable,
}

/// 外に頼むこと。答えの値は `value`。中身を返すものは、それぞれに書く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// この大きさのヒープのブロックを取る。答えは番地。
    Take(u32),
    /// ヒープのブロックを返す。答えは使わない。
    Return(u32),
    /// 区画を作る。答えは番地。
    Face(Face),
    /// 区画を返す。答えは使わない。
    Discard(u32),
    /// 最後のエラーを置く。答えは使わない。
    Note(WinError),
    /// ゲストの関数を呼ぶ。答えは戻り値と、読み戻した中身。
    Call(Invoke),
    /// 最後のエラーを置いてから、ゲストの関数を呼ぶ。答えは [`Need::Call`] と同じ。
    Report(Reporting),
    /// 中身を書いていないこのバイト数の ID3DXBuffer を作る。答えは番地で、ヒープに入らなければ 0。
    Blob(u32),
    /// 中身が `bytes` の ID3DXBuffer を作って `out` へ書く。`out` が NULL なら作らない。答えは使わない。
    Fill {
        /// 出力先。
        out: Va,
        /// 中身。
        bytes: Vec<u8>,
    },
    /// この名前のファイル全体を読む。読めれば答えは 0 と中身。読めなければ [`super::Unopened::code`] で、道筋の失敗なら最後のエラーを置く。
    Read(Text),
    /// この名前の画像の資源 (RT_BITMAP か RT_RCDATA) を引く。答えは中身の番地と、大きさの 4 バイト。無ければ 0 で、最後のエラーを置く。
    Resource {
        /// 引くモジュール。
        module: u32,
        /// 名前。
        name: Text,
    },
}

impl Ask for Need {
    type Reply = Returned;
}

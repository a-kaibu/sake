//! HTML の部品 (ゲストの IE の WebBrowser コントロール) を、ランタイムの側へ任せる口。
//!
//! sake は HTML を解釈も描画もしない。ゲストが渡した文書のバイト列と、部品の画面の座標の長方形と、見えるかだけを出力として
//! 渡す。ゲストが呼ぶ COM の答えは sake が Windows 実機のとおりに返し、受け手の描いた結果はゲストへ戻らない。

use sake_save::Save;
use kome::Instant;

/// HTML の部品の識別 (部品のウィンドウのハンドル)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct PageView(pub u32);

/// 部品の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct PagePlace {
    /// 画面の座標の左上。
    #[save(1)]
    pub left: i32,
    /// 画面の座標の左上。
    #[save(2)]
    pub top: i32,
    /// 幅。
    #[save(3)]
    pub width: u32,
    /// 高さ。
    #[save(4)]
    pub height: u32,
    /// 祖先を含めて見えるか。
    #[save(5)]
    pub shown: bool,
}

/// HTML の部品の変化。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// 部品を開いた。
    Open {
        /// 部品。
        view: PageView,
        /// 場所。
        place: PagePlace,
    },
    /// 部品の場所か、見えるかが変わった。
    Place {
        /// 部品。
        view: PageView,
        /// 新しい場所。
        place: PagePlace,
    },
    /// 部品の文書を替えた。
    Load {
        /// 部品。
        view: PageView,
        /// 替えた時刻 (仮想の時計)。
        at: Instant,
        /// ゲストが渡した文書のバイト列 (文字の符号は文書の BOM と meta が決める)。
        html: Vec<u8>,
    },
    /// 部品を閉じた。
    Close {
        /// 部品。
        view: PageView,
    },
}

/// HTML の部品の表示先 (ブラウザなど)。
///
/// 文書はゲストの内容で、信用できない。表示する側は、スクリプトを動かさず、外部と通信させず、自分のページから切り離した枠
/// (`sandbox` 属性の空の iframe と、`default-src 'none'` に style と data: の像だけを足した Content-Security-Policy) に出す。
pub trait Browser {
    /// 部品の変化を受け取る。
    fn page(&mut self, page: Page);
}

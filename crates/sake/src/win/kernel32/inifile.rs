//! 初期化ファイルの関数の、読み終わるのを待つ間の覚え。関数は `sake-kernel32`、中身の読み書きは `sake-kernel32-core` が持つ。

pub mod write;

use sake_save::Save;

use crate::guest::Va;
use crate::run::CodePage;
use crate::win::api::Api;

/// 問い合わせの種類。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Ask {
    /// GetPrivateProfileStringA。
    #[save(1)]
    Text {
        /// 節の名前 (NULL なら節の名前の一覧)。
        #[save(1)]
        section: Option<Vec<u16>>,
        /// 鍵 (NULL なら節の鍵の一覧)。
        #[save(2)]
        key: Option<Vec<u16>>,
        /// 既定の値 (後ろの空白を除いたもの)。
        #[save(3)]
        default: Vec<u16>,
        /// 入れ物の大きさ (1 以上)。
        #[save(4)]
        size: u32,
    },
    /// GetPrivateProfileIntA。
    #[save(2)]
    Number {
        /// 節の名前。
        #[save(1)]
        section: Vec<u16>,
        /// 鍵。
        #[save(2)]
        key: Vec<u16>,
        /// 既定の値。
        #[save(3)]
        default: u32,
    },
    /// WritePrivateProfileStringA (読み終えてから [`write`] が書く)。
    #[save(3)]
    Write {
        /// 節の名前。
        #[save(1)]
        section: Vec<u16>,
        /// 鍵 (NULL なら節を消す)。
        #[save(2)]
        key: Option<Vec<u16>>,
        /// 値 (NULL なら鍵を消す)。
        #[save(3)]
        value: Option<Vec<u16>>,
    },
}

/// 読み込み中のファイルへの問い合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Query {
    /// 関数の名前。
    #[save(1)]
    pub api: &'static Api,
    /// 問い合わせ。
    #[save(2)]
    pub ask: Ask,
    /// 答えを書く入れ物 (GetPrivateProfileIntA は 0)。
    #[save(3)]
    pub out: Va,
    /// ファイルと答えのコードページ。
    #[save(4)]
    pub code_page: CodePage,
}

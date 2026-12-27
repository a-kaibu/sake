//! 初期化ファイル (.ini) の関数: GetPrivateProfileStringA・GetPrivateProfileIntA (読む規則は下)、WritePrivateProfileStringA
//! (書く規則は [`write`])。
//!
//! Windows 実機 (808、guest/profile.golden) で測った規則:
//! - ファイルの名前に区切り (`\`・`/`) もドライブも無ければ Windows のディレクトリから探す (現在のディレクトリの
//!   ファイルは見つからない)。`.\名前` や完全な名前は CreateFileA と同じく読む。
//! - 行は CR LF で終わる (最後の行は終わりが無くてもよい)。`;` で始まる行は注釈、`=` の無い行は鍵でない。
//!   節の名前 (`[` と `]` の間)、鍵、値、引数の節と鍵の名前は前後の空白とタブを除く。値が同じ引用符 (`"` か `'`)
//!   で囲まれていれば外す (対にならない `"` は残す)。値は最初の `=` の後の全て。
//! - 節と鍵の名前は ASCII の大文字と小文字を区別しない。同じ名前の節は最初の一つだけを読み、同じ鍵は最初が勝つ。
//! - 答えた値は最後のエラーを 0 にする。既定の値を返すと (ファイルが在っても) ERROR_FILE_NOT_FOUND。既定の値は
//!   後ろの空白を除き、NULL なら空。入れ物に入らなければ `大きさ - 1` 文字と 0 を書いて `大きさ - 1` を返し、
//!   値なら ERROR_MORE_DATA、既定の値なら ERROR_FILE_NOT_FOUND。
//! - 鍵が NULL なら節の鍵 (重なりも含み、`=` の無い行と注釈は除く)、節が NULL なら全ての節の名前 (重なりも含む)
//!   を、それぞれ 0 で終えて並べ、最後にもう一つ 0 を置く。入れば最後の 0 を除いた長さで最後のエラーは 0、
//!   入らなければ `大きさ - 2` バイトまで並べて (名前の途中でも) 0 を二つ置き、`大きさ - 2` を返して ERROR_MORE_DATA。
//! - GetPrivateProfileIntA は値の符号 (`+`・`-`)、`0x` の 16 進、10 進の数字を数字でない文字まで読む
//!   (`42abc` は 42、数字の無い値は 0、4294967295 は 0xFFFFFFFF、負の数は 2 の補数)。空の値は既定の値で最後の
//!   エラーは 0、無ければ既定の値で ERROR_FILE_NOT_FOUND、在れば 0。
//!
//! 測っていない形 (Unicode のファイル、CR LF でない行の終わり、字下げした注釈や節、節の前の鍵、ASCII でない
//! 文字の大文字と小文字の照合、ASCII でない値を切ること、32 ビットを超える数、`0X`・`0o`・`0b` など) は
//! `Unsupported` で止める。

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

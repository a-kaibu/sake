//! 鍵の表の関数の引数と答え。

use crate::{Output, Padding};

/// 旗の付いた、鍵のハンドルへの呼び出し。
#[derive(Debug, Clone, Copy)]
pub struct Flagged {
    /// ハンドル。
    pub handle: u32,
    /// dwFlags。
    pub flags: u32,
}

/// 鍵と、それを開いた提供者のハンドル。
#[derive(Debug, Clone, Copy)]
pub struct Opening {
    /// 鍵のハンドル。
    pub key: u32,
    /// 提供者のハンドル。
    pub provider: u32,
}

/// `NCryptCreatePersistedKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Creation<'a> {
    /// pszAlgId。NULL は `None`。
    pub algorithm: Option<&'a [u16]>,
    /// pszKeyName。NULL は `None`。
    pub name: Option<&'a [u16]>,
    /// dwLegacyKeySpec。
    pub spec: u32,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptImportKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Import<'a> {
    /// pszBlobType。NULL は `None`。
    pub kind: Option<&'a [u16]>,
    /// pbData。NULL は `None`。
    pub blob: Option<&'a [u8]>,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptExportKey` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Export<'a> {
    /// pszBlobType。NULL は `None`。
    pub kind: Option<&'a [u16]>,
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptSignHash` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Signing<'a> {
    /// padding info。[`NcryptKeys::info_form`] の形で読んだもの。
    pub padding: Padding,
    /// dwFlags。
    pub flags: u32,
    /// ハッシュ。
    pub hash: &'a [u8],
    /// 出力先の大きさ。出力先が NULL なら `None`。
    pub room: Option<usize>,
}

/// `NCryptVerifySignature` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Verification<'a> {
    /// padding info。[`NcryptKeys::info_form`] の形で読んだもの。
    pub padding: Padding,
    /// dwFlags。
    pub flags: u32,
    /// ハッシュ。
    pub hash: &'a [u8],
    /// 署名。
    pub signature: &'a [u8],
}

/// 鍵のハンドルを受ける関数の答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// 状態と書くもの。
    pub output: Output,
    /// ハンドルが鍵を指していた (そのとき仕上げと署名は最後のエラーを 0 にする)。
    pub on_key: bool,
}

/// `NCryptImportKey` の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// 鍵のハンドルか、断る SECURITY_STATUS。
    pub result: Result<u32, u32>,
    /// 最後のエラーを 0 にするか。
    pub cleared: bool,
}

impl Imported {
    /// 提供者に届く前に断った答え。
    pub(super) const fn failed(status: u32) -> Self {
        Self { result: Err(status), cleared: false }
    }
}

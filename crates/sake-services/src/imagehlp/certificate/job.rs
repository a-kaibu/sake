//! 読み書きを待つあいだ覚える、呼び出しと進み具合。

use sake::guest::Va;
use sake::svc::files::FileKey;
use sake::win::api::Api;
use sake_save::Save;

/// 呼ばれた関数と、その出力先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Call {
    Header {
        index: u32,
        out: Va,
    },
    Data {
        index: u32,
        out: Va,
        length: Va,
    },
    Enumerate {
        kind: u32,
        count: Va,
        indices: Va,
        room: u32,
    },
    Add {
        certificate: Vec<u8>,
        index: Va,
    },
    Remove {
        index: u32,
    },
    Digest {
        level: u32,
        sink: u32,
        handle: u32,
    },
}

/// 進み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 読んでいる。
    Reading,
    /// 読み終えた中身。
    Read(Vec<u8>),
    /// 中身を書いている。`shrink` なら書いた後で長さを切る。
    Writing {
        length: u32,
        shrink: bool,
        then: Then,
    },
    /// 長さを切っている。
    Resizing {
        length: u32,
        then: Then,
    },
    /// 書き終えた。
    Written {
        length: u32,
        shrink: bool,
        then: Then,
    },
}

/// 書き終えた後の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Then {
    /// 書く番号 (ImageAddCertificate)。
    pub(super) index: Option<(Va, u32)>,
    /// 動かさないファイルの位置。`None` なら新しい終わりへ動かす。
    pub(super) kept: Option<u64>,
    /// 失敗の答え (ERROR_INVALID_PARAMETER) か。
    pub(super) failed: bool,
}

/// 待っている呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    pub(super) api: &'static Api,
    pub(super) file: FileKey,
    pub(super) call: Option<Call>,
    pub(super) stage: Stage,
}

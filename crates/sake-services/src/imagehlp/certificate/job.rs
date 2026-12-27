//! 読み書きを待つあいだ覚える、呼び出しと進み具合。

use sake::guest::Va;
use sake::svc::files::FileKey;
use sake::win::api::Api;
use sake_save::Save;

/// 呼ばれた関数と、その出力先。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Call {
    #[save(1)]
    Header {
        #[save(1)]
        index: u32,
        #[save(2)]
        out: Va,
    },
    #[save(2)]
    Data {
        #[save(1)]
        index: u32,
        #[save(2)]
        out: Va,
        #[save(3)]
        length: Va,
    },
    #[save(3)]
    Enumerate {
        #[save(1)]
        kind: u32,
        #[save(2)]
        count: Va,
        #[save(3)]
        indices: Va,
        #[save(4)]
        room: u32,
    },
    #[save(4)]
    Add {
        #[save(1)]
        certificate: Vec<u8>,
        #[save(2)]
        index: Va,
    },
    #[save(5)]
    Remove {
        #[save(1)]
        index: u32,
    },
    #[save(6)]
    Digest {
        #[save(1)]
        level: u32,
        #[save(2)]
        sink: u32,
        #[save(3)]
        handle: u32,
    },
}

/// 進み具合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// 読んでいる。
    #[save(1)]
    Reading,
    /// 読み終えた中身。
    #[save(2)]
    Read(#[save(1)] Vec<u8>),
    /// 中身を書いている。`shrink` なら書いた後で長さを切る。
    #[save(3)]
    Writing {
        #[save(1)]
        length: u32,
        #[save(2)]
        shrink: bool,
        #[save(3)]
        then: Then,
    },
    /// 長さを切っている。
    #[save(4)]
    Resizing {
        #[save(1)]
        length: u32,
        #[save(2)]
        then: Then,
    },
    /// 書き終えた。
    #[save(5)]
    Written {
        #[save(1)]
        length: u32,
        #[save(2)]
        shrink: bool,
        #[save(3)]
        then: Then,
    },
}

/// 書き終えた後の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Then {
    /// 書く番号 (ImageAddCertificate)。
    #[save(1)]
    pub(super) index: Option<(Va, u32)>,
    /// 動かさないファイルの位置。`None` なら新しい終わりへ動かす。
    #[save(2)]
    pub(super) kept: Option<u64>,
    /// 失敗の答え (ERROR_INVALID_PARAMETER) か。
    #[save(3)]
    pub(super) failed: bool,
}

/// 待っている呼び出し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    #[save(1)]
    pub(super) api: &'static Api,
    #[save(2)]
    pub(super) file: FileKey,
    #[save(3)]
    pub(super) call: Option<Call>,
    #[save(4)]
    pub(super) stage: Stage,
}

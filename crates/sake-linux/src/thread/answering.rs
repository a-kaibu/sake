//! 追う側への知らせを残した呼び出し。

/// 追う側への知らせの後で戻す、呼び出しの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Answering {
    /// 戻す値。vfork では子の番号。
    pub(crate) value: u64,
    /// vfork の子がメモリを手放すのを、まだ待っている。
    pub(crate) vfork: bool,
    /// 呼び出しの空間は、まだ止まっている。
    pub(crate) suspended: bool,
}

//! 道筋から ITEMIDLIST を作る呼び出しが残す最後のエラー (guest/parsename.golden)。

use sake_winapi::error::WinError;

/// ERROR_NO_MORE_ITEMS。
pub(crate) const NO_MORE_ITEMS: WinError = WinError::code::<259>();

/// 呼んだ関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// SHParseDisplayName。
    Parse,
    /// ILCreateFromPathW。
    Create,
}

/// 名前の読み取りと記憶域の探索の結末。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// C: の下のファイルかフォルダー。
    Node,
    /// C: の根。
    Drive,
    /// PC (空の名前)。
    Computer,
    /// 無い項目。`nested` は途中のディレクトリが無い。
    Missing {
        /// 途中が無い。
        nested: bool,
    },
    /// 誤った名前。持つ値は名前の読み取りが決めるエラー。
    Malformed(WinError),
    /// 無いドライブ。`first` はプロセスで初めて。
    NoDrive {
        /// 初めて。
        first: bool,
    },
}

/// `call` が `read` の後に残す最後のエラー (`None` は変えない)。`com` はこのスレッドが COM を初期化しているか。
///
/// # 契約
/// - 後: 無い項目は見つからないエラー、COM なしの誤った名前は ERROR_NO_TOKEN @test(tests::a_missing_item_keeps_its_error)
#[must_use]
pub const fn last_error(call: Call, read: Read, com: bool) -> Option<WinError> {
    let cleared = if com { Some(WinError::SUCCESS) } else { None };
    match (read, call) {
        (Read::Missing { nested: true }, _) => Some(WinError::PATH_NOT_FOUND),
        (Read::Missing { nested: false }, _) => Some(WinError::FILE_NOT_FOUND),
        (Read::Malformed(_), _) if !com => Some(WinError::NO_TOKEN),
        (Read::Malformed(error), Call::Parse) => Some(error),
        (Read::Node | Read::Drive, Call::Parse) | (Read::Malformed(_), Call::Create) => Some(WinError::MORE_DATA),
        (Read::Node, Call::Create) => Some(WinError::INVALID_PARAMETER),
        (Read::NoDrive { first: true }, Call::Parse) if !com => Some(NO_MORE_ITEMS),
        (Read::Drive | Read::Computer | Read::NoDrive { .. }, _) => cleared,
    }
}

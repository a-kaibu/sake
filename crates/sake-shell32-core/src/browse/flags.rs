//! BROWSEINFO の ulFlags。

/// BIF_RETURNONLYFSDIRS。
const FOLDERS_ONLY: u32 = 0x0001;
/// BIF_STATUSTEXT。
const STATUS_TEXT: u32 = 0x0004;
/// BIF_BROWSEINCLUDEFILES。
const INCLUDE_FILES: u32 = 0x4000;

/// 従来型の箱の指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Classic {
    /// ファイルも木に出す。
    pub files: bool,
    /// 状態の Static を出す。
    pub status: bool,
}

impl Classic {
    /// 箱の題名。
    #[must_use]
    pub const fn title(self) -> &'static str {
        if self.files { "Browse for Files or Folders" } else { "Browse for Folder" }
    }
}

/// この箱が扱わない旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused(pub u32);

/// 旗 `flags` の従来型の箱。
///
/// # 契約
/// - 拒む: 従来型で測った 3 つの旗の他 (BIF_NEWDIALOGSTYLE と BIF_EDITBOX を含む) は、その旗を `Refused` で返す
/// - 後: ファイルと状態の欄はその旗の有無 @test(tests::the_flags_choose_the_parts)
pub const fn classic(flags: u32) -> Result<Classic, Refused> {
    let other = flags & !(FOLDERS_ONLY | STATUS_TEXT | INCLUDE_FILES);
    if other != 0 {
        return Err(Refused(other));
    }
    Ok(Classic { files: flags & INCLUDE_FILES != 0, status: flags & STATUS_TEXT != 0 })
}

//! 名前と記述子へのシステムコールの、i386 の番号。

/// 名前と記述子へのシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCall {
    /// open。
    Open,
    /// openat。
    OpenAt,
    /// creat。
    Create,
    /// close。
    Close,
    /// close_range。
    CloseRange,
    /// link。
    Link,
    /// linkat。
    LinkAt,
    /// unlink。
    Unlink,
    /// unlinkat。
    UnlinkAt,
    /// chdir。
    Enter,
    /// fchdir。
    EnterOpen,
    /// chmod。
    Mode,
    /// fchmod。
    ModeOpen,
    /// fchmodat。
    ModeAt,
    /// lseek。
    Seek,
    /// _llseek。
    SeekWide,
    /// access。
    Access,
    /// faccessat。
    AccessAt,
    /// faccessat2。
    AccessWith,
    /// rename。
    Rename,
    /// renameat。
    RenameAt,
    /// renameat2。
    RenameWith,
    /// mkdir。
    MakeDirectory,
    /// mkdirat。
    MakeDirectoryAt,
    /// rmdir。
    RemoveDirectory,
    /// dup。
    Duplicate,
    /// dup2。
    DuplicateTo,
    /// dup3。
    DuplicateWith,
    /// pipe。
    Pipe,
    /// pipe2。
    PipeWith,
    /// fcntl・fcntl64。
    DescriptorControl,
    /// umask。
    Mask,
    /// symlink。
    MakeLink,
    /// symlinkat。
    MakeLinkAt,
    /// readlink。
    ReadLink,
    /// readlinkat。
    ReadLinkAt,
    /// truncate。
    Resize,
    /// truncate64。
    ResizeWide,
    /// ftruncate。
    ResizeOpen,
    /// ftruncate64。
    ResizeOpenWide,
    /// stat。
    Stat,
    /// lstat。
    StatLink,
    /// fstat。
    StatOpen,
    /// stat64。
    StatWide,
    /// lstat64。
    StatLinkWide,
    /// fstat64。
    StatOpenWide,
    /// fstatat64。
    StatAt,
    /// statx。
    StatExtended,
    /// pread64。
    ReadAt,
    /// pwrite64。
    WriteAt,
    /// getcwd。
    Current,
    /// utime。
    Touch,
    /// utimes。
    TouchMicros,
    /// futimesat。
    TouchMicrosAt,
    /// utimensat。
    TouchAt,
    /// utimensat_time64。
    TouchAtWide,
}

impl FileCall {
    /// 番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: ファイルのシステムコールの番号でなければ `None`
    /// - 後: i386 の番号 `number` のシステムコール @test(files_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(u32) -> Option<FileCall>)]
    pub(super) const fn numbered(number: u32) -> Option<FileCall> {
        Some(match number {
            5 => FileCall::Open,
            6 => FileCall::Close,
            8 => FileCall::Create,
            9 => FileCall::Link,
            10 => FileCall::Unlink,
            12 => FileCall::Enter,
            15 => FileCall::Mode,
            19 => FileCall::Seek,
            30 => FileCall::Touch,
            33 => FileCall::Access,
            38 => FileCall::Rename,
            39 => FileCall::MakeDirectory,
            40 => FileCall::RemoveDirectory,
            41 => FileCall::Duplicate,
            42 => FileCall::Pipe,
            55 | 221 => FileCall::DescriptorControl,
            60 => FileCall::Mask,
            63 => FileCall::DuplicateTo,
            83 => FileCall::MakeLink,
            85 => FileCall::ReadLink,
            92 => FileCall::Resize,
            93 => FileCall::ResizeOpen,
            94 => FileCall::ModeOpen,
            106 => FileCall::Stat,
            107 => FileCall::StatLink,
            108 => FileCall::StatOpen,
            133 => FileCall::EnterOpen,
            140 => FileCall::SeekWide,
            180 => FileCall::ReadAt,
            181 => FileCall::WriteAt,
            183 => FileCall::Current,
            193 => FileCall::ResizeWide,
            194 => FileCall::ResizeOpenWide,
            195 => FileCall::StatWide,
            196 => FileCall::StatLinkWide,
            197 => FileCall::StatOpenWide,
            271 => FileCall::TouchMicros,
            295 => FileCall::OpenAt,
            296 => FileCall::MakeDirectoryAt,
            299 => FileCall::TouchMicrosAt,
            300 => FileCall::StatAt,
            301 => FileCall::UnlinkAt,
            302 => FileCall::RenameAt,
            303 => FileCall::LinkAt,
            304 => FileCall::MakeLinkAt,
            305 => FileCall::ReadLinkAt,
            306 => FileCall::ModeAt,
            307 => FileCall::AccessAt,
            320 => FileCall::TouchAt,
            330 => FileCall::DuplicateWith,
            331 => FileCall::PipeWith,
            353 => FileCall::RenameWith,
            383 => FileCall::StatExtended,
            412 => FileCall::TouchAtWide,
            436 => FileCall::CloseRange,
            439 => FileCall::AccessWith,
            _ => return None,
        })
    }

    /// 時刻を残しうるか。
    ///
    /// # 契約
    /// - 後: 名前をたどるか、内容か状態を読み書きするなら真 @test(times_match_linux)
    pub(super) const fn keeps_time(self) -> bool {
        match self {
            FileCall::Close | FileCall::CloseRange | FileCall::EnterOpen | FileCall::Seek | FileCall::SeekWide | FileCall::Duplicate | FileCall::DuplicateTo | FileCall::DuplicateWith | FileCall::DescriptorControl | FileCall::Mask | FileCall::StatOpen | FileCall::StatOpenWide | FileCall::Current => false,
            FileCall::Open | FileCall::OpenAt | FileCall::Create | FileCall::Link | FileCall::LinkAt | FileCall::Unlink | FileCall::UnlinkAt | FileCall::Enter | FileCall::Mode | FileCall::ModeOpen | FileCall::ModeAt
            | FileCall::Access | FileCall::AccessAt | FileCall::AccessWith | FileCall::Rename | FileCall::RenameAt | FileCall::RenameWith | FileCall::MakeDirectory | FileCall::MakeDirectoryAt | FileCall::RemoveDirectory
            | FileCall::Pipe | FileCall::PipeWith | FileCall::MakeLink | FileCall::MakeLinkAt | FileCall::ReadLink | FileCall::ReadLinkAt | FileCall::Resize | FileCall::ResizeWide | FileCall::ResizeOpen | FileCall::ResizeOpenWide
            | FileCall::Stat | FileCall::StatLink | FileCall::StatWide | FileCall::StatLinkWide | FileCall::StatAt | FileCall::StatExtended | FileCall::ReadAt | FileCall::WriteAt
            | FileCall::Touch | FileCall::TouchMicros | FileCall::TouchMicrosAt | FileCall::TouchAt | FileCall::TouchAtWide => true,
        }
    }
}

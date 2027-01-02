//! ファイルのシステムコールの種類。

/// 名前と記述子へのシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCall {
    /// socket。
    Socket,
    /// eventfd2。
    Counter,
    /// eventfd (旗の無いもの)。
    CounterPlain,
    /// signalfd4。
    SignalFile,
    /// signalfd (旗の無いもの)。
    SignalFilePlain,
    /// connect。
    Connect,
    /// socketpair。
    SocketPair,
    /// bind。
    Bind,
    /// sendto。
    SendTo,
    /// sendmsg。
    SendMessage,
    /// recvmsg。
    ReceiveMessage,
    /// sendmmsg。
    SendMessages,
    /// recvfrom。
    ReceiveFrom,
    /// shutdown。
    Shutdown,
    /// listen。
    Listen,
    /// accept4。
    Accept,
    /// accept (旗の引数の無いもの)。
    AcceptPlain,
    /// getsockname。
    SocketName,
    /// getpeername。
    PeerName,
    /// getsockopt。
    ReadSetting,
    /// setsockopt。
    WriteSetting,
    /// socketcall (i386 の、ソケットの呼び出しをまとめた一つ)。
    SocketCall,
    /// open。
    Open,
    /// statfs (i386 は 32 ビットの欄)。
    Volume,
    /// statfs64。
    VolumeSized,
    /// fstatfs。
    VolumeOpen,
    /// fstatfs64。
    VolumeOpenSized,
    /// fsync・fdatasync。
    Flush,
    /// flock。
    Lock,
    /// syncfs。
    FlushVolume,
    /// chown32。
    Owner,
    /// lchown32。
    OwnerLink,
    /// fchown32。
    OwnerOpen,
    /// chown (識別は 16 ビット)。
    OwnerShort,
    /// lchown (識別は 16 ビット)。
    OwnerLinkShort,
    /// fchown (識別は 16 ビット)。
    OwnerOpenShort,
    /// fchownat。
    OwnerAt,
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
    /// mknod。
    MakeNode,
    /// mknodat。
    MakeNodeAt,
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
    /// fallocate。
    Allocate,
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
    /// fstat64 (Arm64 の fstat)。
    StatOpenWide,
    /// fstatat64 (Arm64 の newfstatat)。
    StatAt,
    /// statx。
    StatExtended,
    /// pread64。
    ReadAt,
    /// pwrite64。
    WriteAt,
    /// readdir (名前一つ)。
    ListOne,
    /// getdents。
    List,
    /// getdents64。
    ListWide,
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
    /// 時刻を残しうるか。
    ///
    /// # 契約
    /// - 後: 名前をたどるか、内容か状態を読み書きするなら真 @test(times_match_linux)
    pub(in crate::calls) const fn keeps_time(self) -> bool {
        match self {
            FileCall::Socket | FileCall::Counter | FileCall::CounterPlain | FileCall::SignalFile | FileCall::SignalFilePlain | FileCall::Close | FileCall::CloseRange | FileCall::EnterOpen | FileCall::Seek | FileCall::SeekWide | FileCall::Duplicate | FileCall::DuplicateTo | FileCall::DuplicateWith | FileCall::DescriptorControl | FileCall::Mask | FileCall::StatOpen | FileCall::StatOpenWide | FileCall::Current | FileCall::VolumeOpen | FileCall::VolumeOpenSized | FileCall::Flush | FileCall::FlushVolume | FileCall::Lock => false,
            FileCall::Allocate | FileCall::Owner | FileCall::OwnerLink | FileCall::OwnerOpen | FileCall::OwnerShort | FileCall::OwnerLinkShort | FileCall::OwnerOpenShort | FileCall::OwnerAt | FileCall::Volume | FileCall::VolumeSized | FileCall::Open | FileCall::OpenAt | FileCall::Create | FileCall::Link | FileCall::LinkAt | FileCall::Unlink | FileCall::UnlinkAt | FileCall::Enter | FileCall::Mode | FileCall::ModeOpen | FileCall::ModeAt
            | FileCall::Access | FileCall::AccessAt | FileCall::AccessWith | FileCall::Rename | FileCall::RenameAt | FileCall::RenameWith | FileCall::MakeDirectory | FileCall::MakeDirectoryAt | FileCall::RemoveDirectory | FileCall::MakeNode | FileCall::MakeNodeAt
            | FileCall::Pipe | FileCall::PipeWith | FileCall::MakeLink | FileCall::MakeLinkAt | FileCall::ReadLink | FileCall::ReadLinkAt | FileCall::Resize | FileCall::ResizeWide | FileCall::ResizeOpen | FileCall::ResizeOpenWide
            | FileCall::Connect | FileCall::Bind | FileCall::SendTo | FileCall::ReceiveFrom | FileCall::SendMessage | FileCall::SendMessages | FileCall::ReceiveMessage | FileCall::Shutdown | FileCall::Listen | FileCall::Accept | FileCall::AcceptPlain | FileCall::SocketName | FileCall::PeerName | FileCall::ReadSetting | FileCall::WriteSetting | FileCall::SocketPair | FileCall::SocketCall | FileCall::Stat | FileCall::StatLink | FileCall::StatWide | FileCall::StatLinkWide | FileCall::StatAt | FileCall::StatExtended | FileCall::ReadAt | FileCall::WriteAt
            | FileCall::ListOne | FileCall::List | FileCall::ListWide | FileCall::Touch | FileCall::TouchMicros | FileCall::TouchMicrosAt | FileCall::TouchAt | FileCall::TouchAtWide => true,
        }
    }
}

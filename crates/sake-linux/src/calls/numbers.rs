//! システムコールの番号の表。番号は CPU ごとに違う。

use crate::calls::time::Shape;
use crate::abi::Abi;
use crate::calls::Call;
use crate::calls::timer::TimerCall;
use sake_linux_core::privileged::Privileged;

/// 名前と記述子へのシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileCall {
    /// socket。
    Socket,
    /// eventfd2。
    Counter,
    /// eventfd (旗の無いもの)。
    CounterPlain,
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
    /// i386 の番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: ファイルのシステムコールの番号でなければ `None`
    /// - 後: i386 の番号 `number` のシステムコール @test(files_match_linux)
    pub(super) const fn i386(number: u32) -> Option<FileCall> {
        Some(match number {
            5 => FileCall::Open,
            6 => FileCall::Close,
            8 => FileCall::Create,
            9 => FileCall::Link,
            10 => FileCall::Unlink,
            12 => FileCall::Enter,
            14 => FileCall::MakeNode,
            102 => FileCall::SocketCall,
            359 => FileCall::Socket,
            360 => FileCall::SocketPair,
            361 => FileCall::Bind,
            363 => FileCall::Listen,
            364 => FileCall::Accept,
            362 => FileCall::Connect,
            367 => FileCall::SocketName,
            368 => FileCall::PeerName,
            365 => FileCall::ReadSetting,
            366 => FileCall::WriteSetting,
            369 => FileCall::SendTo,
            370 => FileCall::SendMessage,
            345 => FileCall::SendMessages,
            372 => FileCall::ReceiveMessage,
            371 => FileCall::ReceiveFrom,
            373 => FileCall::Shutdown,
            15 => FileCall::Mode,
            19 => FileCall::Seek,
            30 => FileCall::Touch,
            33 => FileCall::Access,
            38 => FileCall::Rename,
            39 => FileCall::MakeDirectory,
            40 => FileCall::RemoveDirectory,
            41 => FileCall::Duplicate,
            42 => FileCall::Pipe,
            323 => FileCall::CounterPlain,
            328 => FileCall::Counter,
            55 | 221 => FileCall::DescriptorControl,
            60 => FileCall::Mask,
            63 => FileCall::DuplicateTo,
            83 => FileCall::MakeLink,
            85 => FileCall::ReadLink,
            89 => FileCall::ListOne,
            92 => FileCall::Resize,
            93 => FileCall::ResizeOpen,
            324 => FileCall::Allocate,
            94 => FileCall::ModeOpen,
            118 | 148 => FileCall::Flush,
            344 => FileCall::FlushVolume,
            212 => FileCall::Owner,
            198 => FileCall::OwnerLink,
            207 => FileCall::OwnerOpen,
            182 => FileCall::OwnerShort,
            16 => FileCall::OwnerLinkShort,
            95 => FileCall::OwnerOpenShort,
            298 => FileCall::OwnerAt,
            99 => FileCall::Volume,
            100 => FileCall::VolumeOpen,
            268 => FileCall::VolumeSized,
            269 => FileCall::VolumeOpenSized,
            106 => FileCall::Stat,
            107 => FileCall::StatLink,
            108 => FileCall::StatOpen,
            133 => FileCall::EnterOpen,
            140 => FileCall::SeekWide,
            141 => FileCall::List,
            180 => FileCall::ReadAt,
            181 => FileCall::WriteAt,
            183 => FileCall::Current,
            193 => FileCall::ResizeWide,
            194 => FileCall::ResizeOpenWide,
            195 => FileCall::StatWide,
            196 => FileCall::StatLinkWide,
            197 => FileCall::StatOpenWide,
            220 => FileCall::ListWide,
            271 => FileCall::TouchMicros,
            295 => FileCall::OpenAt,
            296 => FileCall::MakeDirectoryAt,
            297 => FileCall::MakeNodeAt,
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

    /// Arm64 の番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: ファイルのシステムコールの番号でなければ `None`
    /// - 後: Arm64 の番号 `number` のシステムコール @test(sake-linux::arm64 arm64::programs_end_like_linux)
    pub(super) const fn arm64(number: u32) -> Option<FileCall> {
        Some(match number {
            17 => FileCall::Current,
            19 => FileCall::Counter,
            23 => FileCall::Duplicate,
            24 => FileCall::DuplicateWith,
            25 => FileCall::DescriptorControl,
            33 => FileCall::MakeNodeAt,
            198 => FileCall::Socket,
            199 => FileCall::SocketPair,
            200 => FileCall::Bind,
            201 => FileCall::Listen,
            202 => FileCall::AcceptPlain,
            242 => FileCall::Accept,
            203 => FileCall::Connect,
            204 => FileCall::SocketName,
            205 => FileCall::PeerName,
            209 => FileCall::ReadSetting,
            208 => FileCall::WriteSetting,
            206 => FileCall::SendTo,
            211 => FileCall::SendMessage,
            269 => FileCall::SendMessages,
            212 => FileCall::ReceiveMessage,
            207 => FileCall::ReceiveFrom,
            210 => FileCall::Shutdown,
            34 => FileCall::MakeDirectoryAt,
            35 => FileCall::UnlinkAt,
            36 => FileCall::MakeLinkAt,
            37 => FileCall::LinkAt,
            38 => FileCall::RenameAt,
            82 | 83 => FileCall::Flush,
            267 => FileCall::FlushVolume,
            54 => FileCall::OwnerAt,
            55 => FileCall::OwnerOpen,
            43 => FileCall::Volume,
            44 => FileCall::VolumeOpen,
            45 => FileCall::Resize,
            46 => FileCall::ResizeOpen,
            47 => FileCall::Allocate,
            48 => FileCall::AccessAt,
            49 => FileCall::Enter,
            50 => FileCall::EnterOpen,
            52 => FileCall::ModeOpen,
            53 => FileCall::ModeAt,
            56 => FileCall::OpenAt,
            57 => FileCall::Close,
            59 => FileCall::PipeWith,
            61 => FileCall::ListWide,
            62 => FileCall::Seek,
            67 => FileCall::ReadAt,
            68 => FileCall::WriteAt,
            78 => FileCall::ReadLinkAt,
            79 => FileCall::StatAt,
            80 => FileCall::StatOpenWide,
            88 => FileCall::TouchAt,
            166 => FileCall::Mask,
            276 => FileCall::RenameWith,
            291 => FileCall::StatExtended,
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
            FileCall::Socket | FileCall::Counter | FileCall::CounterPlain | FileCall::Close | FileCall::CloseRange | FileCall::EnterOpen | FileCall::Seek | FileCall::SeekWide | FileCall::Duplicate | FileCall::DuplicateTo | FileCall::DuplicateWith | FileCall::DescriptorControl | FileCall::Mask | FileCall::StatOpen | FileCall::StatOpenWide | FileCall::Current | FileCall::VolumeOpen | FileCall::VolumeOpenSized | FileCall::Flush | FileCall::FlushVolume => false,
            FileCall::Allocate | FileCall::Owner | FileCall::OwnerLink | FileCall::OwnerOpen | FileCall::OwnerShort | FileCall::OwnerLinkShort | FileCall::OwnerOpenShort | FileCall::OwnerAt | FileCall::Volume | FileCall::VolumeSized | FileCall::Open | FileCall::OpenAt | FileCall::Create | FileCall::Link | FileCall::LinkAt | FileCall::Unlink | FileCall::UnlinkAt | FileCall::Enter | FileCall::Mode | FileCall::ModeOpen | FileCall::ModeAt
            | FileCall::Access | FileCall::AccessAt | FileCall::AccessWith | FileCall::Rename | FileCall::RenameAt | FileCall::RenameWith | FileCall::MakeDirectory | FileCall::MakeDirectoryAt | FileCall::RemoveDirectory | FileCall::MakeNode | FileCall::MakeNodeAt
            | FileCall::Pipe | FileCall::PipeWith | FileCall::MakeLink | FileCall::MakeLinkAt | FileCall::ReadLink | FileCall::ReadLinkAt | FileCall::Resize | FileCall::ResizeWide | FileCall::ResizeOpen | FileCall::ResizeOpenWide
            | FileCall::Connect | FileCall::Bind | FileCall::SendTo | FileCall::ReceiveFrom | FileCall::SendMessage | FileCall::SendMessages | FileCall::ReceiveMessage | FileCall::Shutdown | FileCall::Listen | FileCall::Accept | FileCall::AcceptPlain | FileCall::SocketName | FileCall::PeerName | FileCall::ReadSetting | FileCall::WriteSetting | FileCall::SocketPair | FileCall::SocketCall | FileCall::Stat | FileCall::StatLink | FileCall::StatWide | FileCall::StatLinkWide | FileCall::StatAt | FileCall::StatExtended | FileCall::ReadAt | FileCall::WriteAt
            | FileCall::ListOne | FileCall::List | FileCall::ListWide | FileCall::Touch | FileCall::TouchMicros | FileCall::TouchMicrosAt | FileCall::TouchAt | FileCall::TouchAtWide => true,
        }
    }
}

/// `abi` の番号 `number` のシステムコール。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: その番号のシステムコール @test(sort_orders_like_linux) @test(sake-linux::arm64 arm64::programs_end_like_linux)
#[must_use]
pub(crate) const fn numbered(abi: Abi, number: u32) -> Option<Call> {
    match abi {
        Abi::I386 => i386(number),
        Abi::Arm64 => arm64(number),
    }
}

/// i386 の表 (arch/x86/entry/syscalls/syscall_32.tbl)。スレッドの記述子の番号は [`crate::machine::I386`] が持つ。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: i386 の番号 `number` のシステムコール @test(sort_orders_like_linux)
const fn i386(number: u32) -> Option<Call> {
    Some(match number {
        1 => Call::Exit,
        252 => Call::ExitGroup,
        2 => Call::Fork,
        190 => Call::VirtualFork,
        7 => Call::WaitPid,
        114 => Call::Wait,
        284 => Call::WaitId,
        120 => Call::Clone,
        435 => Call::CloneWith,
        3 => Call::Read,
        4 => Call::Write,
        11 => Call::Execute,
        13 => Call::Seconds,
        20 => Call::Process,
        224 => Call::ThreadNumber,
        23 => Call::SetUser16,
        24 | 49 => Call::User16,
        36 => Call::Sync,
        103 => Call::Log,
        240 => Call::Futex(Shape::Long),
        422 => Call::Futex(Shape::Wide),
        45 => Call::Break,
        46 => Call::SetGroup16,
        47 | 50 => Call::Group16,
        54 => Call::Control,
        64 => Call::Parent,
        76 => Call::OldLimit,
        78 => Call::TimeOfDay,
        80 | 205 => Call::Groups,
        91 => Call::Unmap,
        122 => Call::Name,
        125 => Call::Protect,
        145 => Call::ReadVector,
        146 => Call::WriteVector,
        162 => Call::Sleep,
        168 => Call::Poll,
        172 => Call::ProcessControl,
        174 => Call::SignalAction,
        175 => Call::SignalMask,
        186 => Call::SignalStack,
        29 => Call::Pause,
        37 => Call::Kill,
        57 => Call::JoinGroup,
        65 => Call::OwnGroup,
        66 => Call::NewSession,
        132 => Call::GroupOf,
        136 => Call::Personality,
        158 => Call::Yield,
        250 => Call::Advise,
        272 => Call::AdviseWide,
        377 => Call::CopyRange,
        226 => Call::SetAttribute,
        227 => Call::SetLinkAttribute,
        228 => Call::SetOpenAttribute,
        229 => Call::Attribute,
        230 => Call::LinkAttribute,
        231 => Call::OpenAttribute,
        232 => Call::Attributes,
        233 => Call::LinkAttributes,
        234 => Call::OpenAttributes,
        235 => Call::RemoveAttribute,
        236 => Call::RemoveLinkAttribute,
        237 => Call::RemoveOpenAttribute,
        147 => Call::SessionOf,
        238 => Call::ThreadKill,
        270 => Call::ThreadGroupKill,
        116 => Call::System,
        96 => Call::Priority,
        97 => Call::SetPriority,
        241 => Call::SetAffinity,
        242 => Call::Affinity,
        43 => Call::Times,
        21 => Call::Privileged(Privileged::Mount),
        22 => Call::Privileged(Privileged::Unmount),
        52 => Call::Privileged(Privileged::UnmountWith),
        61 => Call::Privileged(Privileged::ChangeRoot),
        74 => Call::Privileged(Privileged::HostName),
        87 => Call::Privileged(Privileged::SwapOn),
        88 => Call::Privileged(Privileged::Reboot),
        115 => Call::Privileged(Privileged::SwapOff),
        121 => Call::Privileged(Privileged::DomainName),
        128 => Call::Privileged(Privileged::InitModule),
        129 => Call::Privileged(Privileged::DeleteModule),
        217 => Call::Privileged(Privileged::PivotRoot),
        310 => Call::Privileged(Privileged::Unshare),
        77 => Call::Usage,
        72 => Call::OldSignalSuspend,
        176 => Call::SignalPending,
        179 => Call::SignalSuspend,
        187 => Call::SendFile,
        191 => Call::Limit,
        192 => Call::Map,
        219 => Call::MemoryAdvise,
        254 => Call::EpollCreate,
        255 => Call::EpollControl,
        256 => Call::EpollWait,
        319 => Call::EpollPwait,
        329 => Call::EpollOpen,
        144 => Call::MemorySync,
        163 => Call::Remap,
        165 => Call::UserTriple16,
        171 => Call::GroupTriple16,
        199 | 201 => Call::User,
        200 | 202 => Call::Group,
        209 => Call::UserTriple,
        211 => Call::GroupTriple,
        213 => Call::SetUser,
        214 => Call::SetGroup,
        239 => Call::SendFile64,
        258 => Call::ThreadAddress,
        265 => Call::Clock,
        266 => Call::Resolution,
        267 => Call::SleepClock,
        311 => Call::RobustList,
        340 => Call::Limits,
        355 => Call::Random,
        358 => Call::ExecuteAt,
        386 => Call::Restartable,
        403 => Call::Clock64,
        406 => Call::Resolution64,
        407 => Call::SleepClock64,
        _ => match (FileCall::i386(number), TimerCall::i386(number)) {
            (Some(call), _) => Call::File(call),
            (None, Some(call)) => Call::Timers(call),
            (None, None) => return None,
        },
    })
}

/// Arm64 の表 (include/uapi/asm-generic/unistd.h)。
///
/// # 契約
/// - 拒む: 実装していない番号なら `None`
/// - 後: Arm64 の番号 `number` のシステムコール @test(sake-linux::arm64 arm64::programs_end_like_linux)
const fn arm64(number: u32) -> Option<Call> {
    Some(match number {
        29 => Call::Control,
        63 => Call::Read,
        64 => Call::Write,
        65 => Call::ReadVector,
        66 => Call::WriteVector,
        71 => Call::SendFile64,
        73 => Call::PollFor,
        81 => Call::Sync,
        98 => Call::Futex(Shape::Long),
        116 => Call::Log,
        5 => Call::SetAttribute,
        6 => Call::SetLinkAttribute,
        7 => Call::SetOpenAttribute,
        8 => Call::Attribute,
        9 => Call::LinkAttribute,
        10 => Call::OpenAttribute,
        11 => Call::Attributes,
        12 => Call::LinkAttributes,
        13 => Call::OpenAttributes,
        14 => Call::RemoveAttribute,
        15 => Call::RemoveLinkAttribute,
        16 => Call::RemoveOpenAttribute,
        92 => Call::Personality,
        124 => Call::Yield,
        223 => Call::Advise,
        285 => Call::CopyRange,
        93 => Call::Exit,
        94 => Call::ExitGroup,
        220 => Call::Clone,
        435 => Call::CloneWith,
        260 => Call::Wait,
        95 => Call::WaitId,
        96 => Call::ThreadAddress,
        99 => Call::RobustList,
        101 => Call::Sleep,
        113 => Call::Clock,
        114 => Call::Resolution,
        115 => Call::SleepClock,
        132 => Call::SignalStack,
        129 => Call::Kill,
        154 => Call::JoinGroup,
        155 => Call::GroupOf,
        156 => Call::SessionOf,
        157 => Call::NewSession,
        130 => Call::ThreadKill,
        131 => Call::ThreadGroupKill,
        133 => Call::SignalSuspend,
        153 => Call::Times,
        39 => Call::Privileged(Privileged::UnmountWith),
        40 => Call::Privileged(Privileged::Mount),
        41 => Call::Privileged(Privileged::PivotRoot),
        51 => Call::Privileged(Privileged::ChangeRoot),
        97 => Call::Privileged(Privileged::Unshare),
        105 => Call::Privileged(Privileged::InitModule),
        106 => Call::Privileged(Privileged::DeleteModule),
        142 => Call::Privileged(Privileged::Reboot),
        161 => Call::Privileged(Privileged::HostName),
        162 => Call::Privileged(Privileged::DomainName),
        224 => Call::Privileged(Privileged::SwapOn),
        225 => Call::Privileged(Privileged::SwapOff),
        179 => Call::System,
        122 => Call::SetAffinity,
        123 => Call::Affinity,
        140 => Call::SetPriority,
        141 => Call::Priority,
        165 => Call::Usage,
        136 => Call::SignalPending,
        134 => Call::SignalAction,
        135 => Call::SignalMask,
        144 => Call::SetGroup,
        146 => Call::SetUser,
        158 => Call::Groups,
        160 => Call::Name,
        163 => Call::Limit,
        167 => Call::ProcessControl,
        169 => Call::TimeOfDay,
        172 => Call::Process,
        178 => Call::ThreadNumber,
        173 => Call::Parent,
        148 => Call::UserTriple,
        150 => Call::GroupTriple,
        174 | 175 => Call::User,
        176 | 177 => Call::Group,
        214 => Call::Break,
        215 => Call::Unmap,
        221 => Call::Execute,
        222 => Call::MapBytes,
        226 => Call::Protect,
        233 => Call::MemoryAdvise,
        20 => Call::EpollOpen,
        21 => Call::EpollControl,
        22 => Call::EpollPwait,
        227 => Call::MemorySync,
        216 => Call::Remap,
        261 => Call::Limits,
        278 => Call::Random,
        281 => Call::ExecuteAt,
        293 => Call::Restartable,
        _ => match (FileCall::arm64(number), TimerCall::arm64(number)) {
            (Some(call), _) => Call::File(call),
            (None, Some(call)) => Call::Timers(call),
            (None, None) => return None,
        },
    })
}

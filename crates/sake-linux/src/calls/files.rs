//! 名前と記述子への操作。意味は [`sake_files`] が持ち、ここは番号・引数の並び・旗のビットを読む。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, len64, low_half};
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::Ownership;
use sake_files::store::Store;
use sake_files::{Access, Create, From, Kind, LastLink, Open, Path, Refusal, Replace, Special, Status, Whence};
use sake_guestmem::region::Region;
use sake_linux_core::socket::Asked;
use crate::calls::socket::Side;
use sake_process::space::within_page;

use crate::abi::Abi;
use crate::calls::stat::{self, Layout, NO_FOLLOW};
use crate::calls::transfer::SMALL_END;
use crate::calls::numbers::FileCall;
use crate::calls::time::Shape;
use crate::disk::stamp;
use crate::calls::{Address, Service, listing, touch};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 名前の長さの上限 (終わりの 0 を含む。PATH_MAX)。
const PATH_MAX: usize = 4096;
/// 今のディレクトリを指す記述子の値 (AT_FDCWD)。
pub(super) const AT_CURRENT: u32 = 0xFFFF_FF9C;
/// 空の名前は、記述子そのもの。
pub(super) const AT_EMPTY_PATH: u32 = 0x1000;
/// unlinkat で、ディレクトリを消す。
const AT_REMOVE_DIRECTORY: u32 = 0x200;
/// linkat で、元の名前の最後のリンクをたどる。
const AT_FOLLOW: u32 = 0x400;

/// 開くときの旗 (i386 の fcntl.h)。他の CPU の値は、[`crate::abi::Abi::open_flags`] で読み替える。
const CREATE: u32 = 0o100;
const EXCLUSIVE: u32 = 0o200;
const TRUNCATE: u32 = 0o1000;
pub(super) const APPEND: u32 = 0o2000;
pub(super) const NONBLOCK: u32 = 0o4000;
const DATA_SYNC: u32 = 0o10000;
pub(super) const ASYNC: u32 = 0o20000;
pub(super) const DIRECT: u32 = 0o40000;
pub(super) const LARGE: u32 = 0o100_000;
const DIRECTORY: u32 = 0o200_000;
const REFUSE_LINK: u32 = 0o400_000;
pub(super) const NOATIME: u32 = 0o1_000_000;
const CLOSE_ON_EXEC: u32 = 0o2_000_000;
/// 内容だけでなく状態も届ける旗。O_SYNC は、これと O_DSYNC の組。
const FULL_SYNC: u32 = 0o4_000_000;
const ONLY_PATH: u32 = 0o10_000_000;
const TEMPORARY: u32 = 0o20_000_000;

/// 旗のビットと状態の旗。
pub(super) const STATUS: [(u32, Status); 6] = [(APPEND, Status::APPEND), (NONBLOCK, Status::NONBLOCK), (ASYNC, Status::ASYNC), (DATA_SYNC, Status::DATA_SYNC), (FULL_SYNC, Status::SYNC), (NOATIME, Status::QUIET)];

/// 旗のビットの示す状態の旗。
///
/// # 契約
/// - 後: 知っている旗の全て @test(files_match_linux)
///
/// 篩型で絞らない: 旗はどの値でも (ゲストが決める)
pub(super) fn status(flags: u32) -> Status {
    Status::from_bits(flags, &STATUS)
}

/// 断る理由の番号。
pub(super) const fn refused(refusal: Refusal) -> Errno {
    match refusal {
        Refusal::NotPermitted => Errno::NotPermitted,
        Refusal::NoEntry => Errno::NoEntry,
        Refusal::NothingThere => Errno::NothingThere,
        Refusal::BadDescriptor => Errno::BadDescriptor,
        Refusal::Denied => Errno::Access,
        Refusal::Exists => Errno::Exists,
        Refusal::NotDirectory => Errno::NotDirectory,
        Refusal::IsDirectory => Errno::IsDirectory,
        Refusal::Invalid => Errno::Invalid,
        Refusal::TooManyOpen => Errno::TooManyOpen,
        Refusal::NotSeekable => Errno::NotSeekable,
        Refusal::NoReader => Errno::NoReader,
        Refusal::WouldBlock => Errno::Again,
        Refusal::TooManyLinks => Errno::TooManyLinks,
        Refusal::NotEmpty => Errno::NotEmpty,
        Refusal::TooLong => Errno::TooLong,
        Refusal::Busy => Errno::Busy,
        Refusal::NotSupported => Errno::NotSupported,
        Refusal::Overflow => Errno::Overflow,
        Refusal::NoSpace => Errno::NoSpace,
        Refusal::Io => Errno::Io,
        Refusal::Running => Errno::Running,
        Refusal::NoDevice => Errno::NoDevice,
        Refusal::MessageTooLong => Errno::MessageTooLong,
        Refusal::NotConnected => Errno::NotConnected,
        Refusal::NotSocket => Errno::NotSocket,
        Refusal::ConnectionRefused => Errno::ConnectionRefused,
        Refusal::TimedOut => Errno::TimedOut,
        Refusal::HostUnreachable => Errno::HostUnreachable,
        Refusal::ConnectionReset => Errno::ConnectionReset,
        Refusal::AddressInUse => Errno::AddressInUse,
        Refusal::AddressNotAvailable => Errno::AddressNotAvailable,
        Refusal::NetworkUnreachable => Errno::NetworkUnreachable,
        Refusal::InProgress => Errno::InProgress,
        Refusal::AlreadyInProgress => Errno::AlreadyInProgress,
        Refusal::ConnectionAborted => Errno::ConnectionAborted,
        Refusal::NoDestination => Errno::NoDestination,
        Refusal::AlreadyConnected => Errno::AlreadyConnected,
        Refusal::WrongType => Errno::WrongType,
        Refusal::FileTooLarge => Errno::TooLarge,
    }
}

/// ファイルの操作の失敗の、システムコールの失敗。
pub(super) const fn failure(failure: sake_files::Failure) -> Failure {
    match failure {
        sake_files::Failure::Refused(refusal) => Failure::Errno(refused(refusal)),
        sake_files::Failure::Unmeasured(case) => Failure::Unsupported(Case::File(case)),
        // (`/proc/<番号>/fd` のリンクを通した、名前の無いものへの操作)
        sake_files::Failure::Unnamed(_) => Failure::Unsupported(Case::File(sake_files::Case::Processes)),
        sake_files::Failure::Broken(what) => Failure::End(state(what)),
    }
}

/// 名前をたどり始める所。
pub(super) const fn start(from: u32) -> From {
    if from == AT_CURRENT { From::Current } else { From::Open(from.cast_signed()) }
}

/// 記述子の番号の答え。
pub(super) fn shown(fd: i32) -> u64 {
    fd.cast_unsigned().into()
}

/// 値の無い答え。
pub(super) fn done(answer: sake_files::Answer<()>) -> Result<u64, Failure> {
    answer.map(|()| 0).map_err(failure)
}

/// 持ち主とグループの引数。`-1` は変えない。
const fn ownership(user: u32, group: u32) -> Ownership {
    let user = if user == u32::MAX { None } else { Some(user) };
    let group = if group == u32::MAX { None } else { Some(group) };
    Ownership { user, group }
}

/// 16 ビットの識別の引数を、32 ビットに広げる。`-1` は `-1` のまま。
const fn widened(id: u32) -> u32 {
    let id = id & 0xFFFF;
    if id == 0xFFFF { u32::MAX } else { id }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ファイルに残す時刻を、今にする。
    ///
    /// # 契約
    /// - 後: この後の操作の時刻は、ホストの壁時計の今 @test(times_match_linux)
    /// - 変える: self.disk, self.host
    pub(super) fn tick(&mut self) {
        self.disk.files.set_now(stamp(self.host.wall()));
    }

    /// ファイルのシステムコール `call`。
    ///
    /// # 契約
    /// - 拒む: Linux と同じ理由の errno か、扱わない使い方
    /// - 後: Linux と同じ答え @test(files_match_linux) @test(the_recorded_sequences_match_linux)
    /// - 変える: self.disk, self.host, self.memory
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 答えを書けないときと、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, FileCall, [u64; 6]) -> Result<u64, Failure>)]
    pub(super) fn file(&mut self, call: FileCall, arguments: [u64; 6]) -> Result<u64, Failure> {
        // 番地と長さは 64 ビットのまま、記述子・旗・権限と、半分ずつ渡される位置は下の 32 ビットだけを見る。
        let [first, second, third, fourth, fifth, sixth] = arguments;
        let [first32, second32, third32, fourth32, fifth32, _] = arguments.map(low32);
        let fd = first32.cast_signed();
        if call.keeps_time() {
            self.tick();
        }
        match call {
            FileCall::Open => self.open(AT_CURRENT, first, second32, third32),
            FileCall::OpenAt => self.open(first32, second, third32, fourth32),
            FileCall::Create => self.open(AT_CURRENT, first, CREATE | TRUNCATE | LARGE | 1, second32),
            FileCall::Close => done(self.disk.files.close(fd)),
            FileCall::CloseRange => self.close_range(first32, second32, third32),
            FileCall::Link => self.link(AT_CURRENT, first, AT_CURRENT, second, 0),
            FileCall::LinkAt => self.link(first32, second, third32, fourth, fifth32),
            FileCall::Unlink => self.remove(AT_CURRENT, first, 0),
            FileCall::RemoveDirectory => self.remove(AT_CURRENT, first, AT_REMOVE_DIRECTORY),
            FileCall::UnlinkAt => self.remove(first32, second, third32),
            FileCall::Enter => {
                let name = self.name_at(first)?;
                done(self.disk.files.enter(Path::here(&name)))
            }
            FileCall::EnterOpen => done(self.disk.files.enter_open(fd)),
            FileCall::Mode => self.set_mode(AT_CURRENT, first, second32),
            FileCall::ModeAt => self.set_mode(first32, second, third32),
            FileCall::ModeOpen => done(self.disk.files.set_mode_open(fd, low_half(second32))),
            FileCall::Owner => self.set_owner(AT_CURRENT, first, ownership(second32, third32), 0),
            FileCall::OwnerLink => self.set_owner(AT_CURRENT, first, ownership(second32, third32), NO_FOLLOW),
            FileCall::OwnerShort => self.set_owner(AT_CURRENT, first, ownership(widened(second32), widened(third32)), 0),
            FileCall::OwnerLinkShort => self.set_owner(AT_CURRENT, first, ownership(widened(second32), widened(third32)), NO_FOLLOW),
            FileCall::OwnerOpen => done(self.disk.files.set_owner_open(fd, ownership(second32, third32))),
            FileCall::OwnerOpenShort => done(self.disk.files.set_owner_open(fd, ownership(widened(second32), widened(third32)))),
            FileCall::OwnerAt => self.set_owner(first32, second, ownership(third32, fourth32), fifth32),
            FileCall::Seek => self.seek(fd, self.abi.signed(second), third32).map(i64::cast_unsigned),
            FileCall::SeekWide => {
                let to = self.seek(fd, self.abi.position([third, second]), fifth32)?;
                if self.memory.copy_out(fourth, &to.to_le_bytes())? < 8 { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
            FileCall::Access => self.access(AT_CURRENT, first, second32, 0),
            FileCall::AccessAt => self.access(first32, second, third32, 0),
            FileCall::AccessWith => self.access(first32, second, third32, fourth32),
            FileCall::Rename => self.rename(AT_CURRENT, first, AT_CURRENT, second, 0),
            FileCall::RenameAt => self.rename(first32, second, third32, fourth, 0),
            FileCall::RenameWith => self.rename(first32, second, third32, fourth, fifth32),
            FileCall::MakeDirectory => self.make_directory(AT_CURRENT, first, second32),
            FileCall::MakeDirectoryAt => self.make_directory(first32, second, third32),
            FileCall::MakeNode => self.make_node(AT_CURRENT, first, second32, third32),
            FileCall::MakeNodeAt => self.make_node(first32, second, third32, fourth32),
            FileCall::Duplicate => self.disk.files.duplicate(fd, 0.., false).map(shown).map_err(failure),
            FileCall::DuplicateTo => self.disk.files.duplicate_to(fd, sake_files::Onto(second32.cast_signed())).map(|()| second32.into()).map_err(failure),
            FileCall::DuplicateWith => {
                if third32 & !CLOSE_ON_EXEC != 0 || first32 == second32 {
                    return Err(Errno::Invalid.into());
                }
                self.disk.files.duplicate_to(fd, sake_files::Onto(second32.cast_signed())).map_err(failure)?;
                self.disk.files.set_close_on_exec(second32.cast_signed(), third32 != 0).map_err(failure)?;
                Ok(second32.into())
            }
            FileCall::Pipe => self.pipe(first, 0),
            FileCall::PipeWith => self.pipe(first, second32),
            FileCall::Socket => self.socket(first32, second32, third32),
            FileCall::Connect => self.connect(fd, second, third32),
            FileCall::Bind => self.bind(fd, second, third32),
            FileCall::SendTo => self.send_to(fd, (second, third), fourth32, (fifth, sixth)),
            FileCall::ReceiveFrom => self.receive_from(fd, (second, third), fourth32, (fifth, sixth)),
            FileCall::Shutdown => self.shutdown(fd, second32),
            FileCall::SendMessage => self.send_message(fd, second, third32),
            FileCall::ReceiveMessage => self.receive_message(fd, second, third32),
            FileCall::SendMessages => self.send_messages(fd, second, (third32, fourth32)),
            FileCall::Listen => self.listen(fd, second32),
            FileCall::Accept => self.accept(fd, second, third, fourth32),
            FileCall::AcceptPlain => self.accept(fd, second, third, 0),
            FileCall::SocketName => self.socket_named(Side::Own, fd, second, third),
            FileCall::PeerName => self.socket_named(Side::Peer, fd, second, third),
            FileCall::ReadSetting => self.read_setting(fd, (second32, third32), (fourth, fifth)),
            FileCall::WriteSetting => self.write_setting(fd, (second32, third32), (fourth, fifth32)),
            FileCall::SocketCall => self.socket_call(first32, second),
            FileCall::SocketPair => self.socket_pair(Asked { domain: first32, kind: second32, protocol: third32 }, fourth),
            FileCall::DescriptorControl => self.descriptor_control(fd, second32, third32),
            FileCall::Mask => Ok(self.disk.files.umask(low_half(first32)).into()),
            FileCall::MakeLink => self.make_link(first, AT_CURRENT, second),
            FileCall::MakeLinkAt => self.make_link(first, second32, third),
            FileCall::ReadLink => self.link_target(AT_CURRENT, first, second, third32),
            FileCall::ReadLinkAt => self.link_target(first32, second, third, fourth32),
            FileCall::Resize => self.resize(first, self.abi.signed(second)),
            FileCall::ResizeWide => self.resize(first, self.abi.position([second, third])),
            FileCall::ResizeOpen => self.resize_open(fd, self.abi.signed(second)),
            FileCall::ResizeOpenWide => self.resize_open(fd, self.abi.position([second, third])),
            FileCall::Allocate => {
                // (32 ビットのプロセスは、位置と長さを半分ずつ二つの引数で渡す)
                let length = match self.abi {
                    Abi::I386 => self.abi.position([fifth, sixth]),
                    Abi::Arm64 => self.abi.signed(fourth),
                };
                let offset = self.abi.position([third, fourth]);
                done(self.disk.files.allocate(fd, second32, sake_files::Part { offset, length }))
            }
            FileCall::Stat => self.stat(AT_CURRENT, first, second, 0, Layout::Narrow),
            FileCall::StatLink => self.stat(AT_CURRENT, first, second, NO_FOLLOW, Layout::Narrow),
            FileCall::StatOpen => self.stat_open(fd, second, Layout::Narrow),
            FileCall::StatWide => self.stat(AT_CURRENT, first, second, 0, stat::whole(self.abi)),
            FileCall::StatLinkWide => self.stat(AT_CURRENT, first, second, NO_FOLLOW, stat::whole(self.abi)),
            FileCall::StatOpenWide => self.stat_open(fd, second, stat::whole(self.abi)),
            FileCall::Volume => self.volume(first, second),
            FileCall::VolumeSized => self.volume_sized(first, second, third),
            FileCall::Flush => self.flush(fd),
            FileCall::FlushVolume => self.flush_volume(fd),
            FileCall::VolumeOpen => self.volume_open(fd, second),
            FileCall::VolumeOpenSized => self.volume_open_sized(fd, second, third),
            FileCall::StatAt => self.stat(first32, second, third, fourth32, stat::whole(self.abi)),
            FileCall::StatExtended => self.stat_extended(first32, second, third32, fourth32, fifth),
            FileCall::ReadAt => self.read_at(fd, (second, third), self.abi.position([fourth, fifth])),
            FileCall::WriteAt => self.write_at(fd, (second, third), self.abi.position([fourth, fifth])),
            FileCall::Touch => self.touch(AT_CURRENT, first, second, 0, touch::Layout::Seconds),
            FileCall::TouchMicros => self.touch(AT_CURRENT, first, second, 0, touch::Layout::Micros),
            FileCall::TouchMicrosAt => self.touch(first32, second, third, 0, touch::Layout::Micros),
            FileCall::TouchAt => self.touch(first32, second, third, fourth32, touch::Layout::Nanos(Shape::Long)),
            FileCall::TouchAtWide => self.touch(first32, second, third, fourth32, touch::Layout::Nanos(Shape::Wide)),
            FileCall::ListOne => self.list_one(fd, second),
            FileCall::List => self.list(fd, second, third32, listing::Layout::Narrow),
            FileCall::ListWide => self.list(fd, second, third32, listing::Layout::Wide),
            FileCall::Current => self.current(first, second),
        }
    }

    /// ゲストの `at` の、0 で終わる名前。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 より先に触れられない番地に当たれば EFAULT、4096 バイトまでに終わらなければ ENAMETOOLONG
    /// - 後: 終わりの 0 を含まない名前 @test(files_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address) -> Result<Vec<u8>, Failure>)]
    pub(super) fn name_at(&mut self, at: Address) -> Result<Vec<u8>, Failure> {
        self.text_at(at, PATH_MAX)?.ok_or(Failure::Errno(Errno::TooLong))
    }

    /// ゲストの `at` の、0 で終わる、終わりの 0 を含めて `most` バイトまでの文字列。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 より先に触れられない番地に当たれば EFAULT
    /// - 後: 終わりの 0 を含まない文字列。`most` バイトまでに終わらなければ `None` @test(running_programs_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, usize) -> Result<Option<Vec<u8>>, Failure>)]
    pub(super) fn text_at(&mut self, at: Address, most: usize) -> Result<Option<Vec<u8>>, Failure> {
        let mut name = Vec::new();
        let mut from = at;
        while name.len() < most {
            // (短い名前のために、ページの終わりか 256 バイトまでずつ読む)
            let mut piece = [0; 256];
            let len = within_page(from, piece.len()).min(most.saturating_sub(name.len()));
            let room = piece.get_mut(..len).ok_or_else(|| state("名前を読む長さ"))?;
            let copied = self.memory.copy_in(from, room)?;
            let read = room.get(..copied).ok_or_else(|| state("読めた名前の長さ"))?;
            if let Some(end) = read.iter().position(|byte| *byte == 0) {
                name.extend_from_slice(read.get(..end).ok_or_else(|| state("名前の終わり"))?);
                return Ok(Some(name));
            }
            if copied < len {
                return Err(Errno::BadAddress.into());
            }
            name.extend_from_slice(read);
            from = from.wrapping_add(len64(copied));
        }
        Ok(None)
    }

    /// 旗が許せば空でもよい名前。
    ///
    /// # 契約
    /// - 拒む: [`Service::name_at`] と同じ
    /// - 後: 名前。`AT_EMPTY_PATH` なら、番地 0 は空の名前 @test(files_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<Vec<u8>, Failure>)]
    pub(super) fn name_or_empty(&mut self, at: Address, flags: u32) -> Result<Vec<u8>, Failure> {
        if at == 0 && flags & AT_EMPTY_PATH != 0 { Err(Failure::Unsupported(Case::EmptyPath)) } else { self.name_at(at) }
    }

    /// openat(2)。
    ///
    /// # 契約
    /// - 拒む: 旗と名前と権限が許さなければその理由、大きなファイルの印が無いのに大きすぎれば EOVERFLOW。向き 3・`O_PATH`・`O_TMPFILE`・`O_DIRECT` は扱わない使い方
    /// - 後: 空いていた最も小さい記述子 @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32) -> Result<u64, Failure>)]
    fn open(&mut self, from: u32, name: Address, flags: u32, permissions: u32) -> Result<u64, Failure> {
        // (名前つきパイプの相手を待っている呼び出しは、記述子を開き終えている)
        if let Some(fd) = self.resumed.and_then(|waits| waits.opened) {
            return self.partner(fd);
        }
        let flags = self.abi.open_flags(flags) | self.abi.opens_large();
        let access = match flags & 3 {
            0 => Access::Read,
            1 => Access::Write,
            2 => Access::ReadWrite,
            _ => return Err(Failure::Unsupported(Case::OpenFlags)),
        };
        if flags & (ONLY_PATH | TEMPORARY | DIRECT) != 0 {
            return Err(Failure::Unsupported(Case::OpenFlags));
        }
        let creates = flags & CREATE != 0;
        if creates && flags & DIRECTORY != 0 {
            return Err(Errno::Invalid.into());
        }
        let create = match (creates, flags & EXCLUSIVE != 0) {
            (false, _) => Create::No,
            (true, false) => Create::Missing(low_half(permissions)),
            (true, true) => Create::New(low_half(permissions)),
        };
        let how = Open {
            access,
            status: status(flags),
            create,
            link: if flags & REFUSE_LINK != 0 { LastLink::Refuse } else { LastLink::Follow },
            truncate: flags & TRUNCATE != 0,
            directory: flags & DIRECTORY != 0,
            largest: (flags & LARGE == 0).then_some(SMALL_END.cast_unsigned()),
            close_on_exec: flags & CLOSE_ON_EXEC != 0,
            kept: flags & (LARGE | DIRECTORY | REFUSE_LINK),
        };
        let name = self.name_at(name)?;
        let path = Path { from: start(from), name: &name };
        let fd = self.disk.files.open(path, how).map_err(failure)?;
        if how.status.has(Status::NONBLOCK) { Ok(shown(fd)) } else { self.partner(fd) }
    }

    /// 開いた `fd` を返す。名前つきパイプの相手が一度も居なければ、待つ。
    ///
    /// # 契約
    /// - 拒む: 相手を待つ間は `Failure::Waits`
    /// - 後: `fd` @test(processes_behave_like_linux)
    fn partner(&self, fd: i32) -> Result<u64, Failure> {
        if self.disk.files.partnered(fd).map_err(failure)? {
            Ok(shown(fd))
        } else {
            Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: 0, until: None, input: false, opened: Some(fd) }))
        }
    }

    /// close_range(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、始めが終わりより大きければ EINVAL
    /// - 後: `first` から `last` までの開いている記述子を、閉じるか、旗があれば exec で閉じる印を付ける @test(files_match_linux)
    /// - 変える: self.disk
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u64, Failure>)]
    fn close_range(&mut self, first: u32, last: u32, flags: u32) -> Result<u64, Failure> {
        // (CLOSE_RANGE_UNSHARE は、表を分け合うスレッドが無いので何もしない)
        if flags & !6 != 0 || first > last {
            return Err(Errno::Invalid.into());
        }
        let limit = |fd: u32| fd.min(i32::MAX.cast_unsigned()).cast_signed();
        for fd in self.disk.files.open_between(limit(first)..=limit(last)) {
            let files = &mut self.disk.files;
            if flags & 4 == 0 { files.close(fd) } else { files.set_close_on_exec(fd, true) }.map_err(failure)?;
        }
        Ok(0)
    }

    /// linkat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前と権限が許さなければその理由。空の名前の記述子そのものは扱わない使い方
    /// - 後: 二つの名前が同じものを指す @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, Address, u32) -> Result<u64, Failure>)]
    fn link(&mut self, from: u32, old: Address, to: u32, new: Address, flags: u32) -> Result<u64, Failure> {
        if flags & !(AT_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let old = self.name_or_empty(old, flags)?;
        if old.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return Err(Failure::Unsupported(Case::EmptyPath));
        }
        let source = Path { from: start(from), name: &old };
        let new = match self.name_at(new) {
            Ok(new) => new,
            // (Linux は、元の名前をたどった後で、読めない名前を断る)
            Err(refused) => return self.disk.files.stat(source, flags & AT_FOLLOW != 0).map_err(failure).and(Err(refused)),
        };
        done(self.disk.files.link(source, flags & AT_FOLLOW != 0, Path { from: start(to), name: &new }))
    }

    /// unlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前と権限と種類が許さなければその理由
    /// - 後: 名前は無い @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32) -> Result<u64, Failure>)]
    fn remove(&mut self, from: u32, name: Address, flags: u32) -> Result<u64, Failure> {
        if flags & !AT_REMOVE_DIRECTORY != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        let path = Path { from: start(from), name: &name };
        done(if flags == 0 { self.disk.files.unlink(path) } else { self.disk.files.remove_directory(path) })
    }

    /// fchmodat(2)。
    ///
    /// # 契約
    /// - 拒む: 名前が無いか、持ち主でなければその理由
    /// - 後: 権限は `permissions` @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32) -> Result<u64, Failure>)]
    fn set_mode(&mut self, from: u32, name: Address, permissions: u32) -> Result<u64, Failure> {
        let name = self.name_at(name)?;
        done(self.disk.files.set_mode(Path { from: start(from), name: &name }, low_half(permissions)))
    }

    /// chown(2)・lchown(2)・fchownat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前に触れられなければ EFAULT、無いか、許されなければその理由
    /// - 後: 持ち主とグループが変わる @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻だけ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, Ownership, u32) -> Result<u64, Failure>)]
    fn set_owner(&mut self, from: u32, name: Address, wanted: Ownership, flags: u32) -> Result<u64, Failure> {
        if flags & !(NO_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_or_empty(name, flags)?;
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return if from == AT_CURRENT {
                done(self.disk.files.set_owner(Path::here(b"."), true, wanted))
            } else {
                done(self.disk.files.set_owner_open(from.cast_signed(), wanted))
            };
        }
        done(self.disk.files.set_owner(Path { from: start(from), name: &name }, flags & NO_FOLLOW == 0, wanted))
    }

    /// lseek(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ EBADF、知らない数え始めか負になる位置なら EINVAL、位置の無いものなら ESPIPE、探す所が無ければ ENXIO
    /// - 後: 新しい位置 @test(files_match_linux)
    /// - 変える: self.disk
    /// - 失敗: 変えうる self.disk — 位置だけ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, i64, u32) -> Result<i64, Failure>)]
    fn seek(&mut self, fd: i32, offset: i64, whence: u32) -> Result<i64, Failure> {
        self.disk.files.opened(fd).map_err(failure)?;
        let whence = match whence {
            0 => Whence::Start,
            1 => Whence::Current,
            2 => Whence::End,
            3 => Whence::Data,
            4 => Whence::Hole,
            _ => return Err(Errno::Invalid.into()),
        };
        self.disk.files.seek(fd, offset, whence).map_err(failure)
    }

    /// faccessat2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない権限か旗なら EINVAL、名前が無いか権限が無ければその理由。空の名前の記述子そのものは扱わない使い方
    /// - 後: `want` の全てをしてよい @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、伸ばしたスタックだけ
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32) -> Result<u64, Failure>)]
    fn access(&mut self, from: u32, name: Address, want: u32, flags: u32) -> Result<u64, Failure> {
        // (AT_EACCESS: 使う人は一つなので、同じ答え)
        if want & !7 != 0 || flags & !(0x200 | NO_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_or_empty(name, flags)?;
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return Err(Failure::Unsupported(Case::EmptyPath));
        }
        let path = Path { from: start(from), name: &name };
        // (リンクそのものは、誰でも全てできる)
        if flags & NO_FOLLOW != 0 && self.disk.files.stat(path, false).map_err(failure)?.kind == Kind::Link {
            return Ok(0);
        }
        done(self.disk.files.may(path, low_half(want)))
    }

    /// renameat2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か並べられない旗なら EINVAL、名前と権限と種類が許さなければその理由。入れ替えと覆いは扱わない使い方
    /// - 後: 元の名前は無く、行き先の名前が同じものを指す @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, Address, u32) -> Result<u64, Failure>)]
    fn rename(&mut self, from: u32, old: Address, to: u32, new: Address, flags: u32) -> Result<u64, Failure> {
        let replace = match flags {
            0 => Replace::Over,
            1 => Replace::Never,
            // (RENAME_EXCHANGE、RENAME_WHITEOUT、RENAME_NOREPLACE との組)
            2 | 4 | 5 => return Err(Failure::Unsupported(Case::ExchangingRename)),
            _ => return Err(Errno::Invalid.into()),
        };
        let old = self.name_at(old)?;
        let source = Path { from: start(from), name: &old };
        let new = match self.name_at(new) {
            Ok(new) => new,
            // (Linux は、元の名前の親までたどった後で、読めない名前を断る)
            Err(refused) => return self.disk.files.reaches(source).map_err(failure).and(Err(refused)),
        };
        done(self.disk.files.rename(source, Path { from: start(to), name: &new }, replace))
    }

    /// mkdirat(2)。
    ///
    /// # 契約
    /// - 拒む: 名前と権限が許さなければその理由
    /// - 後: 空のディレクトリ @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32) -> Result<u64, Failure>)]
    fn make_directory(&mut self, from: u32, name: Address, permissions: u32) -> Result<u64, Failure> {
        let name = self.name_at(name)?;
        done(self.disk.files.make_directory(Path { from: start(from), name: &name }, low_half(permissions)))
    }

    /// mknodat(2)。
    ///
    /// # 契約
    /// - 拒む: ディレクトリは EPERM、知らない種類は EINVAL、装置は EPERM (特権が要る)、名前が許さなければその理由。ソケットの節と番号 0 の文字装置は扱わない使い方
    /// - 後: 空のファイルか名前つきパイプ @test(processes_behave_like_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32) -> Result<u64, Failure>)]
    fn make_node(&mut self, from: u32, name: Address, mode: u32, device: u32) -> Result<u64, Failure> {
        const KIND: u32 = 0o170_000;
        let special = match mode & KIND {
            0 | 0o100_000 => Special::File,
            0o010_000 => Special::Fifo,
            0o020_000 if device == 0 => return Err(Failure::Unsupported(Case::SpecialFile)),
            0o020_000 | 0o060_000 => Special::Device,
            0o140_000 => Special::Socket,
            0o040_000 => return Err(Errno::NotPermitted.into()),
            _ => return Err(Errno::Invalid.into()),
        };
        let name = self.name_at(name)?;
        done(self.disk.files.make_node(Path { from: start(from), name: &name }, special, low_half(mode)))
    }

    /// pipe2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、記述子が二つ空いていなければ EMFILE、書けない番地なら EFAULT。`O_DIRECT` と知らせのパイプは扱わない使い方
    /// - 後: `at` に読む側と書く側の記述子 @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — 一つ目の記述子を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<u64, Failure>)]
    fn pipe(&mut self, at: Address, flags: u32) -> Result<u64, Failure> {
        if flags & !(CLOSE_ON_EXEC | NONBLOCK | DIRECT | EXCLUSIVE) != 0 {
            return Err(Errno::Invalid.into());
        }
        if flags & (DIRECT | EXCLUSIVE) != 0 {
            return Err(Failure::Unsupported(Case::OpenFlags));
        }
        let (read, write) = self.disk.files.pipe().map_err(failure)?;
        for fd in [read, write] {
            self.disk.files.set_status(fd, status(flags & NONBLOCK)).map_err(failure)?;
            self.disk.files.set_close_on_exec(fd, flags & CLOSE_ON_EXEC != 0).map_err(failure)?;
        }
        if self.memory.copy_out(at, &[read.to_le_bytes(), write.to_le_bytes()].concat())? < 8 {
            self.disk.files.close(read).map_err(failure)?;
            self.disk.files.close(write).map_err(failure)?;
            return Err(Errno::BadAddress.into());
        }
        Ok(0)
    }

    /// symlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 名前と権限が許さなければその理由
    /// - 後: `to` を指すシンボリックリンク @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, u32, Address) -> Result<u64, Failure>)]
    fn make_link(&mut self, to: Address, from: u32, name: Address) -> Result<u64, Failure> {
        let to = self.name_at(to)?;
        // (Linux は、指す名前を読むときに空の名前を断る。置く所の名前は、まだ読んでいない)
        if to.is_empty() {
            return Err(Errno::NoEntry.into());
        }
        let name = self.name_at(name)?;
        done(self.disk.files.make_link(&to, Path { from: start(from), name: &name }))
    }

    /// readlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 長さが 0 以下かリンクでなければ EINVAL、名前が無ければその理由、書けなければ EFAULT
    /// - 後: `out` に、指す名前の `len` バイトまで。書いた長さを返し、終わりの 0 は付けない @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — リンクの読んだ時刻と、前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, Address, Address, u32) -> Result<u64, Failure>)]
    fn link_target(&mut self, from: u32, name: Address, out: Address, len: u32) -> Result<u64, Failure> {
        if len.cast_signed() <= 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        // (空の名前は記述子そのもの。リンクを指す記述子は開けないので、開いていれば ENOENT)
        if name.is_empty() && from != AT_CURRENT {
            self.disk.files.opened(from.cast_signed()).map_err(failure)?;
        }
        let to = self.disk.files.link_target(Path { from: start(from), name: &name }).map_err(failure)?;
        let to = to.get(..host_len(len)).absent(Absent::PastEnd, &to);
        if self.memory.copy_out(out, to)? < to.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(len64(to.len()))
    }

    /// ftruncate64(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、書けない記述子か、負の長さか、大きなファイルの印の無い記述子の届かない長さなら EINVAL、大きすぎれば EFBIG
    /// - 後: 長さは `size`。伸ばした所は 0 @test(files_match_linux)
    /// - 変える: self.disk
    /// - 失敗: 変えうる self.disk — 置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, i32, i64) -> Result<u64, Failure>)]
    fn resize_open(&mut self, fd: i32, size: i64) -> Result<u64, Failure> {
        if size < 0 {
            return Err(Errno::Invalid.into());
        }
        done(self.disk.files.resize_open(fd, size))
    }

    /// truncate64(2)。
    ///
    /// # 契約
    /// - 拒む: 負の長さなら EINVAL、名前と権限と種類が許さなければその理由
    /// - 後: 長さは `size` @test(files_match_linux)
    /// - 変える: self.disk, self.memory
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, i64) -> Result<u64, Failure>)]
    fn resize(&mut self, name: Address, size: i64) -> Result<u64, Failure> {
        if size < 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        done(self.disk.files.resize(Path::here(&name), size))
    }

    /// getcwd(2)。
    ///
    /// # 契約
    /// - 拒む: 消されたディレクトリなら ENOENT、入りきらなければ ERANGE、書けなければ EFAULT
    /// - 後: `at` に、0 で終わる名前。その長さ (0 を含む) を返す @test(files_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, Address, u64) -> Result<u64, Failure>)]
    fn current(&mut self, at: Address, len: u64) -> Result<u64, Failure> {
        let mut name = self.disk.files.current().map_err(failure)?;
        name.push(0);
        let needed = len64(name.len());
        if needed > len {
            return Err(Errno::Range.into());
        }
        if self.memory.copy_out(at, &name)? < name.len() { Err(Errno::BadAddress.into()) } else { Ok(needed) }
    }
}

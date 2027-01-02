//! 名前と記述子への操作。意味は [`sake_files`] が持ち、ここは番号・引数の並び・旗のビットを読む。

use crate::calls::Name;
use sake_mem::guest::{len64, low_half};
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Path, Status};
use sake_guestmem::region::Region;
use sake_linux_core::socket::Asked;
use crate::calls::locks::record_command;
use crate::calls::socket::Side;
use sake_process::space::within_page;

use crate::abi::Abi;
use crate::calls::stat::{self, Layout, NO_FOLLOW};
use crate::calls::numbers::FileCall;
use crate::calls::time::Shape;
use crate::disk::stamp;
use crate::calls::{Address, Service, listing, touch};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

mod answers;
mod descriptors;
mod entries;

pub(super) use self::answers::{done, failure, refused, shown, start, status};
use self::answers::{ownership, widened};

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
pub(super) const CREATE: u32 = 0o100;
pub(super) const EXCLUSIVE: u32 = 0o200;
pub(super) const TRUNCATE: u32 = 0o1000;
pub(super) const APPEND: u32 = 0o2000;
pub(super) const NONBLOCK: u32 = 0o4000;
const DATA_SYNC: u32 = 0o10000;
pub(super) const ASYNC: u32 = 0o20000;
pub(super) const DIRECT: u32 = 0o40000;
pub(super) const LARGE: u32 = 0o100_000;
/// `EFD_SEMAPHORE`。
const SEMAPHORE: u32 = 1;
pub(super) const DIRECTORY: u32 = 0o200_000;
pub(super) const REFUSE_LINK: u32 = 0o400_000;
pub(super) const NOATIME: u32 = 0o1_000_000;
pub(crate) const CLOSE_ON_EXEC: u32 = 0o2_000_000;
/// 内容だけでなく状態も届ける旗。O_SYNC は、これと O_DSYNC の組。
const FULL_SYNC: u32 = 0o4_000_000;
pub(super) const ONLY_PATH: u32 = 0o10_000_000;
pub(super) const TEMPORARY: u32 = 0o20_000_000;

/// 旗のビットと状態の旗。
pub(super) const STATUS: [(u32, Status); 6] = [(APPEND, Status::APPEND), (NONBLOCK, Status::NONBLOCK), (ASYNC, Status::ASYNC), (DATA_SYNC, Status::DATA_SYNC), (FULL_SYNC, Status::SYNC), (NOATIME, Status::QUIET)];

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ファイルに残す時刻を、今にする。
    ///
    /// # 契約
    /// - 後: この後の操作の時刻は、ホストの壁時計の今 @test(times_match_linux)
    pub(super) fn tick(&mut self) {
        self.disk.files.set_now(stamp(self.host.wall()));
    }

    /// ファイルのシステムコール `call`。
    ///
    /// # 契約
    /// - 拒む: Linux と同じ理由の errno か、扱わない使い方
    /// - 後: Linux と同じ答え @test(files_match_linux) @test(the_recorded_sequences_match_linux)
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 答えを書けないときと、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, FileCall, [u64; 6]) -> Result<u64, Failure>)]
    pub(super) fn file(&mut self, call: FileCall, arguments: [u64; 6]) -> Result<u64, Failure> {
        // 番地と長さは 64 ビットのまま、記述子・旗・権限と、半分ずつ渡される位置は下の 32 ビットだけを見る。
        let [first, second, third, fourth, fifth, sixth] = arguments;
        let [first32, second32, third32, fourth32, fifth32, _] = arguments.map(low32);
        let fd = first32.cast_signed();
        if call.keeps_time() {
            self.tick();
        }
        let view = self.view();
        match call {
            FileCall::Open => self.open(AT_CURRENT, Name::Guest(first), second32, third32),
            FileCall::OpenAt => self.open(first32, Name::Guest(second), third32, fourth32),
            FileCall::Create => self.open(AT_CURRENT, Name::Guest(first), CREATE | TRUNCATE | LARGE | 1, second32),
            FileCall::Close => done(self.disk.files.close(fd)),
            FileCall::CloseRange => self.close_range(first32, second32, third32),
            FileCall::Link => self.link(AT_CURRENT, Name::Guest(first), AT_CURRENT, Name::Guest(second), 0),
            FileCall::LinkAt => self.link(first32, Name::Guest(second), third32, Name::Guest(fourth), fifth32),
            FileCall::Unlink => self.remove(AT_CURRENT, Name::Guest(first), 0),
            FileCall::RemoveDirectory => self.remove(AT_CURRENT, Name::Guest(first), AT_REMOVE_DIRECTORY),
            FileCall::UnlinkAt => self.remove(first32, Name::Guest(second), third32),
            FileCall::Enter => {
                let name = self.name_at(first)?;
                done(self.disk.files.enter(Path::here(&name)))
            }
            FileCall::EnterOpen => done(self.disk.files.enter_open(fd)),
            FileCall::Mode => self.set_mode(AT_CURRENT, first, second32),
            FileCall::ModeAt => self.set_mode(first32, second, third32),
            FileCall::ModeOpen => done(self.disk.files.set_mode_open(fd, low_half(second32))),
            FileCall::Owner => self.set_owner(AT_CURRENT, first, ownership(view, second32, third32), 0),
            FileCall::OwnerLink => self.set_owner(AT_CURRENT, first, ownership(view, second32, third32), NO_FOLLOW),
            FileCall::OwnerShort => self.set_owner(AT_CURRENT, first, ownership(view, widened(second32), widened(third32)), 0),
            FileCall::OwnerLinkShort => self.set_owner(AT_CURRENT, first, ownership(view, widened(second32), widened(third32)), NO_FOLLOW),
            FileCall::OwnerOpen => done(self.disk.files.set_owner_open(fd, ownership(view, second32, third32))),
            FileCall::OwnerOpenShort => done(self.disk.files.set_owner_open(fd, ownership(view, widened(second32), widened(third32)))),
            FileCall::OwnerAt => self.set_owner(first32, second, ownership(view, third32, fourth32), fifth32),
            FileCall::Seek => self.seek(fd, self.abi.signed(second), third32).map(i64::cast_unsigned),
            FileCall::SeekWide => {
                let to = self.seek(fd, self.abi.position([third, second]), fifth32)?;
                if self.memory.copy_out(fourth, &to.to_le_bytes())? < 8 { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
            FileCall::Access => self.access(AT_CURRENT, first, second32, 0),
            FileCall::AccessAt => self.access(first32, second, third32, 0),
            FileCall::AccessWith => self.access(first32, second, third32, fourth32),
            FileCall::Rename => self.rename(AT_CURRENT, Name::Guest(first), AT_CURRENT, Name::Guest(second), 0),
            FileCall::RenameAt => self.rename(first32, Name::Guest(second), third32, Name::Guest(fourth), 0),
            FileCall::RenameWith => self.rename(first32, Name::Guest(second), third32, Name::Guest(fourth), fifth32),
            FileCall::MakeDirectory => self.make_directory(AT_CURRENT, Name::Guest(first), second32),
            FileCall::MakeDirectoryAt => self.make_directory(first32, Name::Guest(second), third32),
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
            FileCall::Counter => self.counter(first32, second32),
            FileCall::CounterPlain => self.counter(first32, 0),
            FileCall::SignalFile => self.signal_file(fd, second, third, fourth32),
            FileCall::SignalFilePlain => self.signal_file(fd, second, third, 0),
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
            FileCall::DescriptorControl => match record_command(self.abi, second32) {
                Some(command) => self.record_lock(fd, command, third),
                None => match self.signaling_control(fd, second32, third)? {
                    Some(answer) => Ok(answer),
                    None => self.descriptor_control(fd, second32, third32),
                },
            },
            FileCall::Mask => Ok(self.disk.files.umask(low_half(first32)).into()),
            FileCall::MakeLink => self.make_link(Name::Guest(first), AT_CURRENT, Name::Guest(second)),
            FileCall::MakeLinkAt => self.make_link(Name::Guest(first), second32, Name::Guest(third)),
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
                    Abi::Arm64 | Abi::X64 => self.abi.signed(fourth),
                };
                let offset = self.abi.position([third, fourth]);
                let answer = self.disk.files.allocate(fd, second32, sake_files::Part { offset, length });
                self.sized(answer)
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
            FileCall::Lock => self.file_lock(fd, second32),
            FileCall::FlushVolume => self.flush_volume(fd),
            FileCall::VolumeOpen => self.volume_open(fd, second),
            FileCall::VolumeOpenSized => self.volume_open_sized(fd, second, third),
            FileCall::StatAt => self.stat(first32, second, third, fourth32, stat::whole(self.abi)),
            FileCall::StatExtended => {
                // (欄と旗の誤りは、名前を読むより先)
                super::stat::admit_statx(third32, fourth32)?;
                let name = self.name_or_empty(second, third32)?;
                self.stat_extended(first32, Name::Copied(name), third32, fourth32, fifth)
            }
            FileCall::ReadAt => self.read_at(fd, (second, third), self.abi.position([fourth, fifth])),
            FileCall::WriteAt => self.write_at(fd, (second, third), self.abi.position([fourth, fifth])),
            FileCall::Touch => self.touch(AT_CURRENT, first, second, 0, touch::Layout::Seconds),
            FileCall::TouchMicros => self.touch(AT_CURRENT, first, second, 0, touch::Layout::Micros),
            FileCall::TouchMicrosAt => self.touch(first32, second, third, 0, touch::Layout::Micros),
            FileCall::TouchAt => self.touch(first32, second, third, fourth32, touch::Layout::Nanos(Shape::Long)),
            FileCall::TouchAtWide => self.touch(first32, second, third, fourth32, touch::Layout::Nanos(Shape::Wide)),
            FileCall::ListOne => self.list_one(fd, second),
            FileCall::List => self.list(fd, second, third32, listing::old(self.abi)),
            FileCall::ListWide => self.list(fd, second, third32, listing::Layout::Wide),
            FileCall::Current => self.current(first, second),
        }
    }

    /// ゲストの `at` の、0 で終わる名前。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 より先に触れられない番地に当たれば EFAULT、4096 バイトまでに終わらなければ ENAMETOOLONG
    /// - 後: 終わりの 0 を含まない名前 @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Address) -> Result<Vec<u8>, Failure>)]
    pub(super) fn name_at(&mut self, at: Address) -> Result<Vec<u8>, Failure> {
        self.text_at(at, PATH_MAX)?.ok_or(Failure::Errno(Errno::TooLong))
    }

    /// ゲストの `at` の、0 で終わる、終わりの 0 を含めて `most` バイトまでの文字列。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 より先に触れられない番地に当たれば EFAULT
    /// - 後: 終わりの 0 を含まない文字列。`most` バイトまでに終わらなければ `None` @test(running_programs_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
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
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Address, u32) -> Result<Vec<u8>, Failure>)]
    pub(super) fn name_or_empty(&mut self, at: Address, flags: u32) -> Result<Vec<u8>, Failure> {
        if at == 0 && flags & AT_EMPTY_PATH != 0 { Err(Failure::Unsupported(Case::EmptyPath)) } else { self.name_at(at) }
    }
}

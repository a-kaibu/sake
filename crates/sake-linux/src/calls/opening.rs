//! 名前を開く呼び出し。旗を [`sake_files`] の開き方に読み替える。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Access, Create, LastLink, Open, Path, Status, Tmpfile};
use sake_guestmem::region::Region;
use sake_mem::guest::low_half;

use crate::calls::files::{CLOSE_ON_EXEC, CREATE, DIRECT, DIRECTORY, EXCLUSIVE, LARGE, ONLY_PATH, REFUSE_LINK, TEMPORARY, TRUNCATE, failure, shown, start, status};
use crate::calls::transfer::SMALL_END;
use crate::calls::{Address, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 呼び出しの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Name {
    /// ゲストのメモリの番地。
    Guest(Address),
    /// 読み終えた名前 (`io_uring` は受け付けで読む)。
    Copied(Vec<u8>),
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼び出しの名前を読む。
    pub(super) fn fetched_name(&mut self, name: Name) -> Result<Vec<u8>, Failure> {
        match name {
            Name::Guest(at) => self.name_at(at),
            Name::Copied(name) => Ok(name),
        }
    }

    /// openat(2)。
    ///
    /// # 契約
    /// - 拒む: 旗と名前と権限が許さなければその理由、大きなファイルの印が無いのに大きすぎれば EOVERFLOW。向き 3・`O_DIRECT` は扱わない使い方
    /// - 後: 空いていた最も小さい記述子 @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn open(&mut self, from: u32, name: Name, flags: u32, permissions: u32) -> Result<u64, Failure> {
        // (名前つきパイプの相手を待っている呼び出しは、記述子を開き終えている)
        if let Some(fd) = self.resumed.and_then(|waits| waits.opened) {
            return self.partner(fd);
        }
        let flags = self.abi.open_flags(flags) | self.abi.opens_large();
        if flags & ONLY_PATH != 0 {
            return self.open_path(from, name, flags);
        }
        let access = match flags & 3 {
            0 => Access::Read,
            1 => Access::Write,
            2 => Access::ReadWrite,
            _ => return Err(Failure::Unsupported(Case::OpenFlags)),
        };
        if flags & DIRECT != 0 {
            return Err(Failure::Unsupported(Case::OpenFlags));
        }
        let creates = flags & CREATE != 0;
        // (`O_TMPFILE` は `O_DIRECTORY` を含み、作る旗とは組めず、書く向きが要る)
        let unnamed = flags & TEMPORARY != 0;
        if unnamed && (flags & DIRECTORY == 0 || creates || access == Access::Read) {
            return Err(Errno::Invalid.into());
        }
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
            directory: flags & DIRECTORY != 0 && !unnamed,
            largest: (flags & LARGE == 0).then_some(SMALL_END.cast_unsigned()),
            close_on_exec: flags & CLOSE_ON_EXEC != 0,
            kept: flags & (LARGE | DIRECTORY | REFUSE_LINK | TEMPORARY),
        };
        let name = self.fetched_name(name)?;
        let path = Path { from: start(from), name: &name };
        let fd = if unnamed {
            self.disk.files.open_unnamed(path, how, Tmpfile { mode: low_half(permissions), adoptable: flags & EXCLUSIVE == 0 })
        } else {
            self.disk.files.open(path, how)
        }
        .map_err(failure)?;
        self.acquires(fd, flags)?;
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
            Err(Failure::Waits(Waits { case: Case::EndlessPipe, done: 0, until: None, input: false, opened: Some(fd), queued: 0, reading: None }))
        }
    }

    /// openat(2) の `O_PATH`。名前の指す所だけを開く。`O_DIRECTORY`・`O_NOFOLLOW`・`O_CLOEXEC` の他の旗は見ない。
    ///
    /// # 契約
    /// - 拒む: 名前が無いか、たどれなければその理由
    /// - 後: 記述子は名前の指すもの。内容と属性を扱う呼び出しは EBADF @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断る
    fn open_path(&mut self, from: u32, name: Name, flags: u32) -> Result<u64, Failure> {
        let how = Open {
            access: Access::Path,
            status: Status::NONE,
            create: Create::No,
            link: if flags & REFUSE_LINK != 0 { LastLink::Open } else { LastLink::Follow },
            truncate: false,
            directory: flags & DIRECTORY != 0,
            largest: None,
            close_on_exec: flags & CLOSE_ON_EXEC != 0,
            kept: flags & (ONLY_PATH | DIRECTORY | REFUSE_LINK),
        };
        let name = self.fetched_name(name)?;
        self.disk.files.open(Path { from: start(from), name: &name }, how).map(shown).map_err(failure)
    }
}

//! 名前を作り、消し、替えるシステムコール。

use sake_files::Links;
use sake_mem::guest::host_len;
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{len64, low_half};
use sake_core::host::{Clock, Console, Control};
use sake_files::{Ownership, Kind, Path, Replace, Special};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use crate::calls::stat::NO_FOLLOW;
use crate::calls::{Address, Name, Service};
use crate::end::Case;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use super::{AT_CURRENT, AT_EMPTY_PATH, AT_REMOVE_DIRECTORY, AT_FOLLOW, failure, start, done};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// linkat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前と権限が許さなければその理由
    /// - 後: 二つの名前が同じものを指す @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32, Name, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn link(&mut self, from: u32, old: Name, to: u32, new: Name, flags: u32) -> Result<u64, Failure> {
        if flags & !(AT_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let old = match old {
            Name::Guest(at) => self.name_or_empty(at, flags)?,
            Name::Copied(name) => name,
        };
        // (空の名前は記述子そのもので、今のディレクトリなら `.` と同じ)
        let held = old.is_empty() && flags & AT_EMPTY_PATH != 0;
        if held && from != AT_CURRENT {
            let new = self.fetched_name(new)?;
            return done(self.disk.files.link_open(from.cast_signed(), Path { from: start(to), name: &new }));
        }
        let links = if flags & AT_FOLLOW == 0 { Links::Keep } else { Links::Follow };
        let source = Path { from: start(from), name: if held { b"." } else { &old } };
        let new = match self.fetched_name(new) {
            Ok(new) => new,
            // (Linux は、元の名前をたどった後で、読めない名前を断る)
            Err(refused) => return self.disk.files.stat(source, links).map_err(failure).and(Err(refused)),
        };
        done(self.disk.files.link(source, links, Path { from: start(to), name: &new }))
    }

    /// unlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前と権限と種類が許さなければその理由
    /// - 後: 名前は無い @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn remove(&mut self, from: u32, name: Name, flags: u32) -> Result<u64, Failure> {
        if flags & !AT_REMOVE_DIRECTORY != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.fetched_name(name)?;
        let path = Path { from: start(from), name: &name };
        done(if flags == 0 { self.disk.files.unlink(path) } else { self.disk.files.remove_directory(path) })
    }

    /// fchmodat(2)。
    ///
    /// # 契約
    /// - 拒む: 名前が無いか、持ち主でなければその理由
    /// - 後: 権限は `permissions` @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn set_mode(&mut self, from: u32, name: Address, permissions: u32) -> Result<u64, Failure> {
        let name = self.name_at(name)?;
        done(self.disk.files.set_mode(Path { from: start(from), name: &name }, low_half(permissions)))
    }

    /// chown(2)・lchown(2)・fchownat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前に触れられなければ EFAULT、無いか、許されなければその理由
    /// - 後: 持ち主とグループが変わる @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻だけ
    #[flux_rs::spec(fn(&mut Self, u32, Address, Ownership, u32) -> Result<u64, Failure>)]
    pub(super) fn set_owner(&mut self, from: u32, name: Address, wanted: Ownership, flags: u32) -> Result<u64, Failure> {
        if flags & !(NO_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_or_empty(name, flags)?;
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return if from == AT_CURRENT {
                done(self.disk.files.set_owner(Path::here(b"."), Links::Follow, wanted))
            } else {
                done(self.disk.files.set_owner_named(from.cast_signed(), wanted))
            };
        }
        done(self.disk.files.set_owner(Path { from: start(from), name: &name }, if flags & NO_FOLLOW == 0 { Links::Follow } else { Links::Keep }, wanted))
    }

    /// faccessat2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない権限か旗なら EINVAL、名前が無いか権限が無ければその理由。空の名前の記述子そのものは扱わない使い方
    /// - 後: `want` の全てをしてよい @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — たどったリンクの読んだ時刻と、伸ばしたスタックだけ
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn access(&mut self, from: u32, name: Address, want: u32, flags: u32) -> Result<u64, Failure> {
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
        if flags & NO_FOLLOW != 0 && self.disk.files.stat(path, Links::Keep).map_err(failure)?.kind == Kind::Link {
            return Ok(0);
        }
        done(self.disk.files.may(path, low_half(want)))
    }

    /// renameat2(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か並べられない旗なら EINVAL、名前と権限と種類が許さなければその理由。入れ替えと覆いは扱わない使い方
    /// - 後: 元の名前は無く、行き先の名前が同じものを指す @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32, Name, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn rename(&mut self, from: u32, old: Name, to: u32, new: Name, flags: u32) -> Result<u64, Failure> {
        let replace = match flags {
            0 => Replace::Over,
            1 => Replace::Never,
            // (RENAME_EXCHANGE、RENAME_WHITEOUT、RENAME_NOREPLACE との組)
            2 | 4 | 5 => return Err(Failure::Unsupported(Case::ExchangingRename)),
            _ => return Err(Errno::Invalid.into()),
        };
        let old = self.fetched_name(old)?;
        let source = Path { from: start(from), name: &old };
        let new = match self.fetched_name(new) {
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
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, Name, u32) -> Result<u64, Failure>)]
    pub(in crate::calls) fn make_directory(&mut self, from: u32, name: Name, permissions: u32) -> Result<u64, Failure> {
        let name = self.fetched_name(name)?;
        done(self.disk.files.make_directory(Path { from: start(from), name: &name }, low_half(permissions)))
    }

    /// mknodat(2)。
    ///
    /// # 契約
    /// - 拒む: ディレクトリは EPERM、知らない種類は EINVAL、装置は EPERM (特権が要る)、名前が許さなければその理由。ソケットの節と番号 0 の文字装置は扱わない使い方
    /// - 後: 空のファイルか名前つきパイプ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk, self.memory — スタックを伸ばした後で断るか、置き場所の失敗のとき
    #[flux_rs::spec(fn(&mut Self, u32, Address, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn make_node(&mut self, from: u32, name: Address, mode: u32, device: u32) -> Result<u64, Failure> {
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

    /// symlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 名前と権限が許さなければその理由
    /// - 後: `to` を指すシンボリックリンク @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Name, u32, Name) -> Result<u64, Failure>)]
    pub(in crate::calls) fn make_link(&mut self, to: Name, from: u32, name: Name) -> Result<u64, Failure> {
        let to = self.fetched_name(to)?;
        // (Linux は、指す名前を読むときに空の名前を断る。置く所の名前は、まだ読んでいない)
        if to.is_empty() {
            return Err(Errno::NoEntry.into());
        }
        let name = self.fetched_name(name)?;
        done(self.disk.files.make_link(&to, Path { from: start(from), name: &name }))
    }

    /// readlinkat(2)。
    ///
    /// # 契約
    /// - 拒む: 長さが 0 以下かリンクでなければ EINVAL、名前が無ければその理由、書けなければ EFAULT
    /// - 後: `out` に、指す名前の `len` バイトまで。書いた長さを返し、終わりの 0 は付けない @test(files_match_linux)
    /// - 失敗: 変えうる self.disk, self.memory — リンクの読んだ時刻と、前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u32, Address, Address, u32) -> Result<u64, Failure>)]
    pub(super) fn link_target(&mut self, from: u32, name: Address, out: Address, len: u32) -> Result<u64, Failure> {
        if len.cast_signed() <= 0 {
            return Err(Errno::Invalid.into());
        }
        let name = self.name_at(name)?;
        // (空の名前は記述子そのもの)
        let to = if name.is_empty() && from != AT_CURRENT {
            self.disk.files.link_target_open(from.cast_signed())
        } else {
            self.disk.files.link_target(Path { from: start(from), name: &name })
        }.map_err(failure)?;
        let to = to.get(..host_len(len)).absent(Absent::PastEnd, &to);
        if self.memory.copy_out(out, to)? < to.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(len64(to.len()))
    }
}

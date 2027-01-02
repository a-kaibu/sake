//! 利用者の名前空間を作る呼び出しと、番号の対応のファイルへの書き込み。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{IdFile, Process, Told};
use sake_guestmem::region::Region;
use sake_linux_core::userns::parse::MOST_BYTES;
use sake_linux_core::userns::table::{Credentials, Side, Touching};
use sake_mem::guest::len64;

use super::{Failure, Service};
use crate::calls::values::{narrow, transfer};
use sake_cpu::alu::low32;
use crate::calls::{IdentityCall, Outcome};
use sake_linux_core::capability::Access;
use crate::calls::files::failure;
use crate::calls::Piece;
use crate::thread::{IdWidth, file_owner};
use crate::errno::Errno;
use crate::input::Input;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 呼んだプロセスの実効の利用者とグループ。
    pub(super) const fn effective(&self) -> Credentials {
        let identity = self.identity();
        Credentials { user: identity.user, group: identity.group }
    }

    /// 呼んだプロセスが、作った名前空間の権限を持つか。
    pub(super) fn capable(&self) -> bool {
        self.disk.users.capable(self.process.number())
    }

    /// プロセス `target` の `uid_map`・`gid_map`・`setgroups` へ `pieces` を書く。塊ごとに一度の書き込みになる。
    ///
    /// # 契約
    /// - 拒む: 一つ目の塊がページ以上なら EINVAL、読めなければ EFAULT、他は利用者の表の通り
    /// - 後: 書けた塊の長さの合計。位置は変わらない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — 断られた塊の手前まで書いて止まる
    pub(super) fn write_ids(&mut self, target: Process, file: IdFile, pieces: &[Piece]) -> Result<u64, Failure> {
        let (writer, own) = (self.process.number(), self.effective());
        let mut total = 0_u64;
        for &(at, len) in pieces {
            match self.write_id(Touching { actor: writer, target: target.0 }, own, file, (at, len)) {
                Ok(()) => total = total.saturating_add(len64(transfer(len))),
                Err(_) if total > 0 => break,
                Err(refused) => return Err(refused),
            }
        }
        self.disk.settle_users().map_err(failure)?;
        Ok(total)
    }

    /// 内容を OS の層が作るもので、位置を指した書き込みの扱いが違うものなら、その答え。
    ///
    /// # 契約
    /// - 拒む: `comm` は ESPIPE (開いた向きより先に断る)、番号の対応は位置 0 の他は EINVAL
    /// - 後: 他の記述子は `None` @test(processes_behave_like_linux)
    pub(super) fn write_told_at(&mut self, fd: i32, piece: Piece, offset: i64) -> Option<Result<u64, Failure>> {
        let told = self.disk.files.told(fd)?;
        if let Told::IdMap(process, file) = told {
            return Some(if offset == 0 { self.write_ids(process, file, &[piece]) } else { Err(Errno::Invalid.into()) });
        }
        // (`coredump_filter` は位置を見ない)
        if let Told::CoreFilter(process) = told {
            return Some(self.write_core_filter(process, &[piece]));
        }
        if let Told::TimeOffsets(process) = told {
            return Some(if offset == 0 { self.write_offsets(process, &[piece]) } else { Err(Errno::Invalid.into()) });
        }
        (matches!(told, Told::Name(_)) && offset >= 0).then(|| Err(Errno::NotSeekable.into()))
    }

    /// 識別の呼び出し。番号は呼んだプロセスの名前空間のもの。
    pub(super) fn identity_call(&mut self, call: IdentityCall, first: u64, second: u64) -> Result<Outcome, Failure> {
        let wanted = low32(first);
        let value = match call {
            IdentityCall::SetId(Side::User, width) => self.set_user_id(width.wanted(wanted)),
            IdentityCall::SetId(Side::Group, width) => self.set_group_id(width.wanted(wanted)),
            IdentityCall::FileOwner(side, width) => self.set_file_owner(side, width, wanted),
            IdentityCall::Capabilities(Access::Get) => return self.capget(first, second),
            IdentityCall::Capabilities(Access::Set) => self.capset(first, second),
        };
        value.map(Outcome::Answer)
    }

    /// `setuid`。番号は呼んだプロセスの名前空間のもの。
    pub(super) fn set_user_id(&mut self, wanted: u32) -> Result<u64, Failure> {
        let ids = self.view().users;
        let capable = self.disk.users.capable(self.process.number());
        self.thread.set_user(wanted, ids, capable).map_err(Failure::from)
    }

    /// `setfsuid`・`setfsgid`。答えは替える前の番号で、番号は呼んだプロセスの名前空間のもの。
    pub(super) fn set_file_owner(&self, side: Side, width: IdWidth, wanted: u32) -> Result<u64, Failure> {
        let wanted = width.wanted(wanted);
        let (ids, now) = match side {
            Side::User => (self.view().users, self.identity().user),
            Side::Group => (self.view().groups, self.identity().group),
        };
        let capable = self.disk.users.capable(self.process.number()) || self.identity().superuser();
        file_owner(now, ids.global(wanted), capable)?;
        let old = ids.seen(now);
        Ok(match width {
            IdWidth::Short => narrow(old).into(),
            IdWidth::Full => old.into(),
        })
    }

    /// `setgid`。番号は呼んだプロセスの名前空間のもの。
    pub(super) fn set_group_id(&mut self, wanted: u32) -> Result<u64, Failure> {
        let ids = self.view().groups;
        let capable = self.disk.users.capable(self.process.number());
        self.thread.set_group(wanted, ids, capable).map_err(Failure::from)
    }

    /// 名前空間の設定のファイルへ書く一つの塊の内容。
    ///
    /// # 契約
    /// - 拒む: ページ以上なら EINVAL、読めなければ EFAULT
    pub(in crate::calls) fn setting_text(&mut self, (at, len): Piece) -> Result<Vec<u8>, Failure> {
        let wanted = transfer(len);
        if wanted >= MOST_BYTES {
            return Err(Errno::Invalid.into());
        }
        let mut text = vec![0; wanted];
        if self.memory.copy_in(at, &mut text)? < wanted {
            return Err(Errno::BadAddress.into());
        }
        Ok(text)
    }

    /// 一つの塊を書く。
    fn write_id(&mut self, touching: Touching, own: Credentials, file: IdFile, (at, len): Piece) -> Result<(), Failure> {
        let text = self.setting_text((at, len))?;
        match file {
            IdFile::Users => self.disk.users.write_map(touching, own, Side::User, &text)?,
            IdFile::Groups => self.disk.users.write_map(touching, own, Side::Group, &text)?,
            IdFile::Setgroups => self.disk.users.write_setgroups(touching, own, &text)?,
        }
        Ok(())
    }
}

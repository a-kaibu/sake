//! プロセスを作る操作の帳簿: `posix_spawn` の属性と記述子の操作、子の終わりと `waitpid`。答えは macOS の記録
//! (kikizake の `mac/objc/golden/spawn`) による。

use crate::usage::Usage;
use sake_num::{Absent, OrAbsent as _};

/// `posix_spawnattr_setflags` の旗。
pub mod flag {
    /// 子を `setpgroup` の組にする。
    pub const SETPGROUP: u16 = 0x0002;
    /// `setsigdefault` の番号を既定の動作にする。
    pub const SETSIGDEF: u16 = 0x0004;
    /// 記述子の操作が置いた番号の他は閉じる。
    pub const CLOEXEC_DEFAULT: u16 = 0x4000;
}

/// `posix_spawnattr_t` の指すもの。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes {
    /// 旗。
    pub flags: u16,
    /// `setpgroup` の組。
    pub group: i32,
    /// `setsigdefault` の番号の集まり。
    pub defaults: u32,
}

/// 記述子 `from` を `to` にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duplicate {
    /// 元の番号。
    pub from: i32,
    /// 置く番号。
    pub to: i32,
}

/// `posix_spawn_file_actions_t` の指すもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileActions(pub Vec<Duplicate>);

impl FileActions {
    /// 操作の置く番号か (`CLOEXEC_DEFAULT` でも残る)。
    ///
    /// # 契約
    /// - 後: 置く番号のどれかなら真 @test(actions_keep_what_they_put)
    #[must_use]
    pub fn puts(&self, fd: i32) -> bool {
        self.0.iter().any(|duplicate| duplicate.to == fd)
    }
}

/// `posix_spawn` の属性か記述子の操作の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    /// 属性。
    Attributes(Attributes),
    /// 記述子の操作。
    Actions(FileActions),
}

/// `init` が返した番地ごとの中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objects(Vec<(u64, Object)>);

impl Objects {
    /// `at` に新しく置く。
    ///
    /// # 契約
    /// - 後: `at` の中身は `object` @test(objects_are_kept_by_address)
    pub fn put(&mut self, at: u64, object: Object) {
        self.0.retain(|(known, _)| *known != at);
        self.0.push((at, object));
    }

    /// `at` の中身。
    ///
    /// # 契約
    /// - 後: 最後に置いて、まだ取り除いていないもの @test(objects_are_kept_by_address)
    #[must_use]
    pub fn get_mut(&mut self, at: u64) -> Option<&mut Object> {
        self.0.iter_mut().find(|(known, _)| *known == at).map(|(_, object)| object)
    }

    /// `at` の中身を取り除く。
    ///
    /// # 契約
    /// - 後: あったなら真で、もう引けない @test(objects_are_kept_by_address)
    pub fn remove(&mut self, at: u64) -> bool {
        let before = self.0.len();
        self.0.retain(|(known, _)| *known != at);
        self.0.len() < before
    }
}

/// 子の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// `exit` の値。
    Exited(u8),
    /// 番号のシグナル。
    Signaled(u8),
}

impl Status {
    /// `waitpid` の書く語。
    ///
    /// # 契約
    /// - 後: 終了は値を 8 ビット左に、シグナルは番号 @test(statuses_are_written_as_on_macos)
    #[must_use]
    pub fn word(self) -> u32 {
        match self {
            Status::Exited(code) => u32::from(code) << 8,
            Status::Signaled(number) => u32::from(number),
        }
    }
}

/// `waitpid` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waited {
    /// 終わった子を受け取った。
    Reaped {
        /// 子の番号。
        child: u32,
        /// 終わり方。
        status: Status,
        /// 子の使った量。
        usage: Usage,
    },
    /// 待つ子がまだ動いている。
    Running,
    /// そういう子は居ない (`ECHILD`)。
    NoChild,
}

/// 受け取っていない子。終わった子は終わり方を持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Children(Vec<(u32, Option<(Status, Usage)>)>);

impl Children {
    /// 子が増えた。
    ///
    /// # 契約
    /// - 後: `child` は動いている子 @test(children_are_reaped_once)
    pub fn add(&mut self, child: u32) {
        self.0.push((child, None));
    }

    /// 子が `usage` を使って `status` で終わった。
    ///
    /// # 契約
    /// - 後: 次の `reap` が受け取れる @test(children_are_reaped_once)
    pub fn end(&mut self, child: u32, status: Status, usage: Usage) {
        for (known, ended) in &mut self.0 {
            if *known == child {
                *ended = Some((status, usage));
            }
        }
    }

    /// まだ受け取っていない子か。
    #[must_use]
    pub fn holds(&self, child: u32) -> bool {
        self.0.iter().any(|(known, _)| *known == child)
    }

    /// `child` の番号の子 (`None` はどの子でも) を一つ受け取る。
    ///
    /// # 契約
    /// - 後: 終わった子は一度だけ受け取れる。当たる子が居なければ [`Waited::NoChild`] @test(children_are_reaped_once)
    pub fn reap(&mut self, child: Option<u32>) -> Waited {
        let matches = |known: u32| child.is_none_or(|asked| asked == known);
        let ended = self.0.iter().enumerate().find_map(|(at, (known, status))| status.filter(|_| matches(*known)).map(|ended| (at, *known, ended)));
        if let Some((at, known, (status, usage))) = ended {
            self.0.remove(at);
            return Waited::Reaped { child: known, status, usage };
        }
        let running = self.0.iter().any(|(known, _)| matches(*known));
        running.then_some(Waited::Running).absent(Absent::NotFound, Waited::NoChild)
    }
}

#[cfg(test)]
mod tests;

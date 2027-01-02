//! 時刻を頼まれた値にする操作 (`utimensat` の系統)。

use crate::Links;
use crate::store::Store;
use crate::table::Target;
use crate::times::{Times, Touch};
use crate::tree::{Reached, WRITE};
use crate::{Answer, Case, Failure, Files, Identity, Manner, Path, Refusal};

impl<S: Store> Files<S> {
    /// 名前の指すものの時刻を変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、値を頼んで持ち主でないか、今の時刻だけを頼んで持ち主でも書けるものでもなければ `Refusal`。macOS は `Failure::Unmeasured`
    /// - 後: 時刻は `touch` の通りで、状態を変えた時刻は今 @test(touching_matches_linux)
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(touching_matches_linux)
    pub fn touch(&mut self, path: Path<'_>, follow: Links, touch: Touch) -> Answer<()> {
        let reached = self.reach(path, follow)?;
        self.touch_node(&reached, touch)
    }

    /// 開いたものの時刻を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前のものと同じ理由で変えられなければ `Refusal`、macOS か外の口なら `Failure::Unmeasured`
    /// - 後: 時刻は `touch` の通りで、状態を変えた時刻は今 @test(touching_matches_linux)
    /// - 失敗: 何も変えない @test(touching_matches_linux)
    #[flux_rs::spec(fn(&mut Self, i32, Touch) -> Result<(), Failure>)]
    pub fn touch_open(&mut self, fd: i32, touch: Touch) -> Answer<()> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => {
                let reached = self.reach_open(fd, id)?;
                self.touch_node(&reached, touch)
            }
            // (パイプの持ち主は、いつも作ったこのプロセスの利用者)
            Target::PipeRead(id) | Target::PipeWrite(id) => {
                if self.rules.manner == Manner::Xnu {
                    return Err(Refusal::Invalid.into());
                }
                self.touchable()?;
                self.table.touch_pipe(id, touch, self.tree.now())
            }
            Target::Outside(_) | Target::Ring(_) => Err(Failure::Unmeasured(Case::Outside)),
            Target::Socket(id) | Target::Inet(id) | Target::Route(id) => {
                if self.rules.manner == Manner::Xnu {
                    return Err(Failure::Unmeasured(Case::Outside));
                }
                self.touchable()?;
                let now = self.tree.now();
                self.table.socket_mut(id)?.times.touch(touch, now);
                Ok(())
            }
            Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Process(_) | Target::Listener(_) => Err(Refusal::NotSupported.into()),
        }
    }

    /// この OS と利用者の、時刻の変え方を確かめてあるか。
    const fn touchable(&self) -> Answer<()> {
        match (self.rules.manner, self.own.identity) {
            (Manner::Linux | Manner::Xnu, Identity { user: 0, .. }) => Err(Failure::Unmeasured(Case::Superuser)),
            (Manner::Linux | Manner::Xnu, _) => Ok(()),
        }
    }

    /// 木の中のものの時刻を変える。
    fn touch_node(&mut self, reached: &Reached, touch: Touch) -> Answer<()> {
        let id = reached.node;
        self.tree.writable(reached.mount)?;
        self.touchable()?;
        if self.immutable(id)? {
            return Err(Refusal::NotPermitted.into());
        }
        self.tree.plain(id)?;
        if self.tree.node(id)?.owner.user != self.own.identity.user {
            if touch != Touch::NOW {
                return Err(Refusal::NotPermitted.into());
            }
            self.tree.permit(id, self.own, WRITE)?;
        }
        self.tree.touch(reached, touch, self.rules.reading)
    }

    /// 開いたものの時刻を見る (macOS の fstat)。残していない読んだ時刻は、ここで残る。
    ///
    /// # 契約
    /// - 後: 時刻は macOS の答え。パイプの読んだ時刻は、読む側なら最後に読んだ時、書く側なら作った時 @test(every_time_is_as_on_macos)
    pub fn times_open(&mut self, fd: i32) -> Answer<Times> {
        match self.table.description(fd)?.target {
            Target::Node(id) | Target::Fifo { node: id, .. } | Target::Terminal { node: id, .. } => {
                self.tree.look(id)?;
                self.tree.times(id)
            }
            Target::PipeRead(id) => self.table.pipe_times(id, true),
            Target::PipeWrite(id) => self.table.pipe_times(id, false),
            Target::Outside(_) | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Process(_) | Target::Listener(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }
}

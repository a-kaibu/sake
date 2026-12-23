//! 時刻を頼まれた値にする操作 (`utimensat` の系統)。

use crate::store::Store;
use crate::table::Target;
use crate::times::Touch;
use crate::tree::{NodeId, WRITE};
use crate::{Answer, Case, Failure, Files, Identity, Manner, Path, Refusal};

impl<S: Store> Files<S> {
    /// 名前の指すものの時刻を変える。
    ///
    /// # 契約
    /// - 拒む: 無いか、値を頼んで持ち主でないか、今の時刻だけを頼んで持ち主でも書けるものでもなければ `Refusal`。macOS は `Failure::Unmeasured`
    /// - 後: 時刻は `touch` の通りで、状態を変えた時刻は今 @test(touching_matches_linux)
    /// - 変える: self.tree
    /// - 失敗: 変えうる self.tree — たどったリンクの読んだ時刻だけ @test(touching_matches_linux)
    pub fn touch(&mut self, path: Path<'_>, follow: bool, touch: Touch) -> Answer<()> {
        let id = self.existing(path, follow)?;
        self.touch_node(id, touch)
    }

    /// 開いたものの時刻を変える。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、名前のものと同じ理由で変えられなければ `Refusal`、macOS か外の口なら `Failure::Unmeasured`
    /// - 後: 時刻は `touch` の通りで、状態を変えた時刻は今 @test(touching_matches_linux)
    /// - 変える: self.tree, self.table
    /// - 失敗: 何も変えない @test(touching_matches_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (開いていなければ断る)
    #[flux_rs::spec(fn(&mut Self, i32, Touch) -> Result<(), Failure>)]
    pub fn touch_open(&mut self, fd: i32, touch: Touch) -> Answer<()> {
        match self.table.description(fd)?.target {
            Target::Node(id) => self.touch_node(id, touch),
            // (パイプの持ち主は、いつも作ったこのプロセスの利用者)
            Target::PipeRead(id) | Target::PipeWrite(id) => {
                self.touchable()?;
                self.table.touch_pipe(id, touch, self.tree.now())
            }
            Target::Outside(_) => Err(Failure::Unmeasured(Case::Outside)),
        }
    }

    /// この OS と利用者の、時刻の変え方を確かめてあるか。
    ///
    /// # 契約
    /// - 拒む: macOS か、特権の利用者なら `Failure::Unmeasured`
    /// - 後: 確かめてあれば `()`
    const fn touchable(&self) -> Answer<()> {
        match (self.rules.manner, self.identity) {
            (Manner::Xnu, _) => Err(Failure::Unmeasured(Case::Times)),
            (Manner::Linux, Identity { user: 0, .. }) => Err(Failure::Unmeasured(Case::Superuser)),
            (Manner::Linux, _) => Ok(()),
        }
    }

    /// 木の中のものの時刻を変える。
    ///
    /// # 契約
    /// - 拒む: 持ち主でなければ、値を頼むと `Refusal::NotPermitted`、今の時刻だけを頼んで書けなければ `Refusal::Denied`
    /// - 後: 時刻は `touch` の通りで、状態を変えた時刻は今
    /// - 変える: self.tree
    /// - 失敗: 何も変えない
    fn touch_node(&mut self, id: NodeId, touch: Touch) -> Answer<()> {
        self.touchable()?;
        self.tree.plain(id)?;
        if self.tree.node(id)?.owner.user != self.identity.user {
            if touch != Touch::NOW {
                return Err(Refusal::NotPermitted.into());
            }
            self.tree.permit(id, self.identity, WRITE)?;
        }
        self.tree.touch(id, touch)
    }
}

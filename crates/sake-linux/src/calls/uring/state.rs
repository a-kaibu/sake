//! 開いている輪の全てと、分け合うメモリへの窓。

use sake_guestmem::region::Region;
use sake_linux_core::uring::{Part, Ring, Shared};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_process::abort::Abort;
use sake_process::space::{Object, Space, Spaces};

use crate::end::End;

/// 一つの輪の OS の側の様子。
#[derive(Debug)]
pub(super) struct Instance {
    pub(super) ring: Ring,
    /// `IORING_SETUP_*`。
    pub(super) flags: u32,
    /// 作ったスレッドの番号。
    pub(super) submitter: u32,
}

/// 開いている輪の全て。全てのプロセスで分け合う。
#[derive(Debug, Default)]
pub(crate) struct Rings(BTreeMap<u64, Instance>);

impl Rings {
    pub(super) fn insert(&mut self, number: u64, instance: Instance) {
        self.0.insert(number, instance);
    }

    pub(super) fn get_mut(&mut self, number: u64) -> Option<&mut Instance> {
        self.0.get_mut(&number)
    }

    /// 形。
    pub(super) fn get(&self, number: u64) -> Option<&Instance> {
        self.0.get(&number)
    }

    /// 開いている輪が無いか。
    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// どの記述子も指さず、どの番地にも置いていない輪を捨てて、内容を手放す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 残る輪は `open` か `mapped` にある @test(uring::rings_behave_like_linux)
    pub(crate) fn release<R: Region>(&mut self, spaces: &mut Spaces<R>, open: &[u64], mapped: &BTreeSet<u64>) -> Result<(), End> {
        let mut gone = Vec::new();
        for number in self.0.keys() {
            if !open.contains(number) && !mapped.contains(number) {
                gone.push(*number);
            }
        }
        for number in gone {
            self.0.remove(&number);
            for part in [Part::Rings, Part::Entries] {
                spaces.discard_sparse(Object::Queue { number, part: part.index() })?;
            }
        }
        Ok(())
    }
}

/// 輪 `number` の分け合うメモリを、番地を通さずに読み書きする窓。
pub(super) struct Window<'w, 'a, R> {
    pub(super) space: &'w mut Space<'a, R>,
    pub(super) number: u64,
}

impl<R: Region> Shared for Window<'_, '_, R> {
    type Failure = Abort;

    fn read(&mut self, part: Part, at: u64, out: &mut [u8]) -> Result<(), Abort> {
        self.space.read_sparse(Object::Queue { number: self.number, part: part.index() }, at, out)
    }

    fn write(&mut self, part: Part, at: u64, data: &[u8]) -> Result<(), Abort> {
        self.space.write_sparse(Object::Queue { number: self.number, part: part.index() }, at, data)
    }
}

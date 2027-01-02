//! `pthread_atfork` の関数の順 (macOS 26 Intel、kikizake の mac/objc/condition.m): `prepare` は登録の逆の順、`parent` と `child` は
//! 登録の順。

/// 登録した関数の番地。0 のものは置かない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Handlers {
    prepare: Vec<u64>,
    parent: Vec<u64>,
    child: Vec<u64>,
}

/// `pthread_atfork` の一度の登録の、三つの関数の番地 (0 は無し)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    /// `fork` の前に呼ぶ。
    pub prepare: u64,
    /// 親で呼ぶ。
    pub parent: u64,
    /// 子で呼ぶ。
    pub child: u64,
}

/// `fork` の中の呼ぶ場面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// `fork` の前。
    Prepare,
    /// 親に戻る前。
    Parent,
    /// 子に戻る前。
    Child,
}

impl Handlers {
    /// `pthread_atfork(prepare, parent, child)`。
    pub fn add(&mut self, Registration { prepare, parent, child }: Registration) {
        for (list, at) in [(&mut self.prepare, prepare), (&mut self.parent, parent), (&mut self.child, child)] {
            if at != 0 {
                list.push(at);
            }
        }
    }

    /// `moment` に `index` 番目に呼ぶ関数。
    ///
    /// # 契約
    /// - 後: `prepare` は後に登録したものから、他は登録した順 @test(handlers_run_in_the_documented_order)
    #[must_use]
    pub fn nth(&self, moment: Moment, index: usize) -> Option<u64> {
        match moment {
            Moment::Prepare => self.prepare.iter().rev().nth(index),
            Moment::Parent => self.parent.get(index),
            Moment::Child => self.child.get(index),
        }
        .copied()
    }
}

#[cfg(test)]
mod tests;

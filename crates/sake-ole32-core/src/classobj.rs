//! 登録したクラスのオブジェクトの表と、オブジェクトの関数を呼んだ続きの形。測った決まりと処理は [`calls`]。

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;

use crate::classes::{Clsid, Table};

pub mod calls;

/// CLSCTX_LOCAL_SERVER。
const LOCAL_SERVER: u32 = 4;

/// 登録の表と、登録したスレッド。
#[derive(Debug, Default, Save)]
pub struct Classes {
    /// 表。
    pub table: Table,
    /// 表の登録をしたスレッド。
    pub owner: Option<ThreadId>,
}

impl Classes {
    /// スレッド `thread` が表を使えるか (登録が無いか、登録したスレッドか)。
    #[must_use]
    pub fn open_to(&self, thread: ThreadId) -> bool {
        self.table.is_empty() || self.owner == Some(thread)
    }

    /// 文脈 `context` の要求が、クラス `class` をほかのプロセスへの登録から受けるか (受けるなら代理を通るので測っていない)。
    #[must_use]
    pub fn through_proxy(&self, class: &Clsid, context: u32) -> bool {
        context & LOCAL_SERVER != 0 && self.table.serves_locally(class)
    }
}

/// 求める口と、置く場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Instance {
    /// 求める IID の番地。
    pub iid: Va,
    /// 出力先。
    pub out: WordOut,
}

/// 取り出したクラスのオブジェクトの使い道。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Wanted {
    /// 求められた口を渡す (CoGetClassObject)。
    Object(Instance),
    /// IClassFactory でインスタンスを作る (CoCreateInstance)。
    Instance(Instance),
}

/// 取り消しを終えた後。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum After {
    /// S_OK を返す (CoRevokeClassObject)。
    Answer,
    /// エラーの情報を手放す (最後の CoUninitialize)。
    LetGo,
}

/// 取り消す登録の残り。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Revocation {
    /// 今取り消しているオブジェクト。
    pub object: u32,
    /// この後に取り消すオブジェクト (後ろから取る)。
    pub later: Vec<u32>,
    /// 全て取り消した後。
    pub after: After,
}

/// オブジェクトの関数が戻った後の続き。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub enum Next {
    /// 取り出すオブジェクトを AddRef した。
    Held {
        /// クラスのオブジェクト。
        object: u32,
        /// 取り出した後にすること。
        wanted: Wanted,
    },
    /// QueryInterface を頼んだ。
    Asked {
        /// クラスのオブジェクト。
        object: u32,
        /// 作るインスタンス。
        instance: Option<Instance>,
    },
    /// 取り出しの AddRef を Release した。
    Gotten {
        /// QueryInterface の答え。
        answer: u32,
        /// 取り出した口 (インスタンスを作るとき)。
        factory: u32,
        /// 作るインスタンス。
        instance: Option<Instance>,
    },
    /// CreateInstance を呼んだ。
    Made {
        /// Release する IClassFactory。
        factory: u32,
    },
    /// 最後の関数が戻った。最後のエラーを置いて `answer` を返す。
    Finished {
        /// 関数の答え。
        answer: u32,
    },
    /// REGCLS_AGILE の口を尋ねた。
    Agile {
        /// クラスのオブジェクト。
        object: u32,
        /// IMarshal も尋ね終えた。
        marshal: bool,
    },
    /// 取り消すオブジェクトに IMarshal を尋ねた。
    Marshals(Box<Revocation>),
    /// 取り消すオブジェクトに IUnknown を尋ねた。
    Identity(Box<Revocation>),
    /// IUnknown の参照を Release した。
    Unasked(Box<Revocation>),
    /// 登録の参照を Release した。
    Dropped(Box<Revocation>),
    /// 登録を AddRef した。S_OK を返す。
    Registered,
    /// 終わるアパートメントのドラッグして落とす先と受け渡しの控えを Release した。
    Disconnected {
        /// まだ Release していない先 (後ろから呼ぶ)。
        rest: Vec<u32>,
        /// 最後の CoUninitialize か。
        last: bool,
    },
    /// 手放したエラーの情報を Release した。0 を返す。
    LetGo,
}

#[cfg(test)]
mod tests {
    use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, Start};
    use proptest::prelude::*;

    use super::Classes;

    proptest! {
        /// 登録したスレッドは自分の表を触れ、他のスレッドは空の表だけを触れる。代理を通るのは、ほかのプロセスへの要求で、
        /// クラスがほかのプロセスへ登録してあるときだけ。
        #[test]
        fn a_table_belongs_to_the_thread_that_registered(rows in prop::collection::vec((0u8..4, prop::sample::select(vec![1u32, 4, 5])), 0..4), asked in 0u8..4, context in prop::sample::select(vec![1u32, 4, 5, 0x17])) {
            let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
            let (process, _) = kernel.create_process(AddrWidth::Bits32, PageSize::new(0x1000).unwrap()).unwrap();
            let [mine, other] = std::array::from_fn(|_| kernel.create_thread(process, Start::Ready).unwrap().0);
            let mut classes = Classes { owner: Some(mine), ..Classes::default() };
            for (class, context) in &rows {
                classes.table.register([*class; 16], 1, crate::classes::Terms { context: *context, flags: 1 }).unwrap();
            }
            prop_assert!(classes.open_to(mine));
            prop_assert_eq!(classes.open_to(other), rows.is_empty());
            let local = rows.iter().any(|(class, context)| *class == asked && *context != 1);
            prop_assert_eq!(classes.through_proxy(&[asked; 16], context), local && context != 1);
        }
    }
}

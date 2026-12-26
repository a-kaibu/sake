//! 失敗の台本: どの呼び出しの何回目を失敗させるか、何回目の転送をどれだけ遅らせるか。
//!
//! [`crate::Behavior`] は全ての呼び出しに同じ振る舞いをさせる。台本は一回ごとに違わせる。

use std::collections::BTreeMap;

use kome::Duration;
use sake::guest::host_len;
use sake::host::StorageError;

/// 失敗を差し込める呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Call {
    /// [`sake::host::Namespace::open`]。
    Open,
    /// [`sake::host::Namespace::change`]。
    Change,
    /// [`sake::host::Namespace::relocate`]。
    Relocate,
    /// [`sake::host::Namespace::link`] と [`sake::host::Namespace::links`]。
    Link,
    /// [`sake::host::Namespace::list`]。
    List,
    /// 転送 (読み出し、書き込み、長さの変更)。
    Transfer,
    /// 標準出力と標準エラーへの書き込み。
    Console,
}

impl Call {
    /// 全ての呼び出し。
    pub const ALL: [Call; 7] = [Call::Open, Call::Change, Call::Relocate, Call::Link, Call::List, Call::Transfer, Call::Console];
}

/// 一回の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// 呼び出し。
    pub call: Call,
    /// その呼び出しの何回目か (0 から)。
    pub nth: u32,
    /// 返す失敗。
    pub error: StorageError,
}

/// 失敗と遅れの台本。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    /// 失敗させる呼び出し。
    pub faults: Vec<Fault>,
    /// 転送ごとに [`crate::Behavior::latency`] に足す時間。受けた順に使い、尽きたら初めから使う。終端の順が入れ替わる。
    pub delays: Vec<Duration>,
}

/// 台本と、呼び出しごとに数えた回数。
#[derive(Clone, Debug, Default)]
pub(crate) struct Acting {
    script: Script,
    seen: BTreeMap<Call, u32>,
}

impl Acting {
    pub(crate) const fn new(script: Script) -> Acting {
        Acting { script, seen: BTreeMap::new() }
    }

    /// `call` を一回数え、台本がこの回を失敗させるなら、その失敗。
    pub(crate) fn fault(&mut self, call: Call) -> Option<StorageError> {
        let seen = self.seen.entry(call).or_insert(0);
        let nth = *seen;
        *seen = seen.saturating_add(1);
        self.script.faults.iter().find(|fault| fault.call == call && fault.nth == nth).map(|fault| fault.error)
    }

    /// これから受ける転送の遅れ ([`Acting::fault`] で転送を数える前に呼ぶ)。
    pub(crate) fn delay(&self) -> Duration {
        let nth = self.seen.get(&Call::Transfer).copied().unwrap_or(0);
        let at = host_len(nth).checked_rem(self.script.delays.len());
        at.and_then(|at| self.script.delays.get(at)).copied().unwrap_or(Duration::from_nanos(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Behavior, FakeHost};
    use sake::host::{Create, HostPath, Namespace, OpenHow};

    const HOW: OpenHow = OpenHow { read: true, write: true, create: Create::IfMissing, truncate: false };

    fn path() -> HostPath {
        HostPath::new(vec![sake::text::Wtf8::from("a")])
    }

    #[test]
    fn only_the_named_call_fails() {
        let mut host = FakeHost::new(Behavior::default());
        host.set_script(Script { faults: vec![Fault { call: Call::Open, nth: 1, error: StorageError::AccessDenied }], delays: Vec::new() });
        assert!(host.open(&path(), HOW).is_ok());
        assert_eq!(host.open(&path(), HOW), Err(StorageError::AccessDenied));
        assert!(host.open(&path(), HOW).is_ok());
    }
}

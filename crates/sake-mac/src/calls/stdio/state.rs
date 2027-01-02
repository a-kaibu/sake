//! libSystem の状態の始まりと、関数の終わり方。

use sake_ordered::BTreeMap;

use sake_macho::Template;

use super::{Libc, Spawned, streams};
use crate::calls::Messaging;

impl Libc {
    /// `fork` した子の状態。親子の帳簿は空。
    pub(crate) fn forked(&self) -> Libc {
        Libc {
            heap: self.heap.clone(),
            held: self.held.clone(),
            standard: self.standard.clone(),
            made: self.made,
            streams: self.streams,
            opened: self.opened.clone(),
            input: self.input,
            handlers: self.handlers.clone(),
            local: self.local.clone(),
            loaded: self.loaded.clone(),
            listings: self.listings.clone(),
            threads: self.threads.clone(),
            executable: self.executable.clone(),
            semaphores: self.semaphores.clone(),
            // (子には `fork` を呼んだスレッドだけがあり、待っているスレッドは無い)
            conditions: BTreeMap::new(),
            atfork: self.atfork.clone(),
            keys: self.keys.clone(),
            locale: self.locale,
            localized: self.localized,
            random: self.random,
            described: self.described,
            logged: self.logged,
            zone: self.zone,
            parent: self.parent,
            template: self.template,
            kin: self.kin.forked(),
            codecs: self.codecs.forked(),
            messaging: self.messaging.clone(),
        }
    }

    /// Objective-C のランタイムの状態。
    pub(crate) const fn messaging(&self) -> Option<&Messaging> {
        self.messaging.as_ref()
    }

    /// Objective-C のランタイムの状態。
    pub(crate) const fn messaging_mut(&mut self) -> Option<&mut Messaging> {
        self.messaging.as_mut()
    }

    /// `streams` の `FILE *` を持つ、何も書かず何も確保していない状態。
    pub(crate) fn new(executable: &[u8], streams: [(u64, u8); 2], input: u64, messaging: Option<Messaging>, template: Option<Template>) -> Libc {
        // (標準入力は、開いたストリームの一つめ)
        Libc { executable: executable.to_vec(), streams, input, opened: vec![Some(streams::Stream::input(input))], messaging, template, ..Libc::default() }
    }
}

/// `FILE *` の指すストリーム。
/// 関数の終わり方。
pub(super) enum Done {
    /// 戻り値。
    Value(u64),
    /// XMM0 に置く倍精度の戻り値のビット。
    Double(u64),
    /// `abort` する。
    Abort,
    /// libdispatch がプロセスを止める (`ud2`)。
    Trap,
    /// スレッドを作る。
    Spawn(Spawned),
    /// 子のプロセスを作る ([`super::Libc::kin`] の頼み)。
    Launch,
    /// 今のプロセスを写す (`fork`)。
    Fork,
    /// 待つスレッドが終わっていない。
    Blocked,
    /// 起こされるか、この時刻 (起動からのナノ秒) になるまで待つ。
    Until(u64),
    /// 今のスレッドが終わる。
    Over,
    /// 他のスレッドに譲る。
    Yield,
    /// ゲストの後始末の関数 `at` を `value` で呼ぶ。
    Destroy {
        at: u64,
        value: u64,
    },
    /// ゲストの比較関数 `at` を二つの番地で呼ぶ。
    Compare {
        at: u64,
        left: u64,
        right: u64,
    },
    /// ゲストの関数 `at` を五つまでの引数で呼ぶ。
    Call {
        at: u64,
        args: [u64; 5],
    },
    /// レジスタと命令の番地を置き直して、その枠へ移る。
    Enter(Box<sake_mac_unwind::Registers>),
}

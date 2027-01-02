//! `getservbyname`・`getservbyport`・`getprotobyname`・`getprotobynumber` と、`gethostbyname`・`gethostbyaddr` ([`host`])。
//!
//! 答えはスレッドごとの、HOSTENT・SERVENT・PROTOENT それぞれに一つの入れ物に並べる (同じスレッドの同じ種類の次の呼び出しが
//! 上書きする)。成功は最後のエラーを 0 にし、失敗は NULL を返す。どれも WSAStartup の前は WSANOTINITIALISED (guest/hostent.golden、
//! guest/netservices.golden)。

use kome::ThreadId;
use sake_kernel32_core::handles::NetOwner;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::Word;

use super::{Record, Service, encoded, protocol_named, protocol_numbered, service_at, service_named};
use crate::cases::Ws2_32Case;
use crate::sockets::name::{NameAsk, Named};
use crate::winsock::Machine;

pub mod host;
#[cfg(test)]
mod tests;

/// 一つの入れ物の大きさ。
const BLOCK: u32 = 4096;
/// 読む名前の上限 (NI_MAXHOST)。これより長い名前はどの表にも無い。
const NAME_LIMIT: usize = 1025;

/// 入れ物の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Slot {
    /// HOSTENT。
    Host,
    /// SERVENT。
    Service,
    /// PROTOENT。
    Protocol,
}

/// スレッドごとの入れ物 (プロセスのヒープのブロック)。スレッドの終わりに返す。
#[derive(Debug, Default, Save)]
pub struct Blocks(BTreeMap<(ThreadId, Slot), u32>);

impl Blocks {
    /// 終わったスレッド `thread` の入れ物を、覚えから外す。
    pub fn left(&mut self, thread: ThreadId) -> Vec<u32> {
        [Slot::Host, Slot::Service, Slot::Protocol].into_iter().filter_map(|slot| self.0.remove(&(thread, slot))).collect()
    }
}

/// 名前の表の関数が借りる状態。
pub struct Databases<'a> {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub started: u32,
    /// 機械の中の通信の表。
    pub machine: &'a mut Machine<NetOwner>,
    /// スレッドごとの入れ物。
    pub blocks: &'a mut Blocks,
    /// 呼ぶ側の答えを待っているスレッドと、その問いの番号。
    pub looking: &'a mut BTreeMap<ThreadId, u64>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// この機械の名前。
    pub host: &'a [u8],
    /// プログラムの番地の幅。
    pub width: Word,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum DatabaseNext {
    /// 呼ぶ側が名前を引くのを待っている。
    Looking {
        /// 引いている名前。
        name: Vec<u8>,
    },
    /// 取った入れ物に答えを並べる。
    Fill {
        /// 答え。
        record: Record,
        /// 入れ物の種類。
        slot: Slot,
    },
}

/// 一手。
pub type Flow = Step<NameAsk, DatabaseNext>;

/// NULL を返して最後のエラーを `error` にする。
const fn nothing(error: WinError) -> Flow {
    Step::Done(Answer::fail(error, 0))
}

impl Databases<'_> {
    /// `at` の文字列。長すぎるものは `None`。
    fn name(&mut self, at: Va) -> Result<Option<Vec<u8>>, Halt> {
        refuse_fault(self.guest.c_string(at, NAME_LIMIT), Ws2_32Case::ResolveBadPointer)
    }

    /// 手順の指定。NULL は指定なし。
    fn asked(&mut self, at: Va) -> Result<Option<Vec<u8>>, Halt> {
        if at.get() == 0 { Ok(None) } else { self.name(at) }
    }

    /// 答え `record` を呼んだスレッドの `slot` の入れ物へ並べる。入れ物が無ければ取る頼み。
    fn answer(&mut self, record: Record, slot: Slot) -> Result<Flow, Halt> {
        match self.blocks.0.get(&(self.thread, slot)).copied() {
            Some(at) => self.fill(&record, at),
            None => Ok(Step::Ask(NameAsk::Allocate(vec![BLOCK]), DatabaseNext::Fill { record, slot })),
        }
    }

    /// `record` を `at` へ並べて、`at` を返す。
    fn fill(&mut self, record: &Record, at: u32) -> Result<Flow, Halt> {
        let block = encoded(record, at, self.width).filter(|block| u32::try_from(block.len()).is_ok_and(|length| length <= BLOCK));
        let block = block.ok_or(Halt::Refused(Ws2_32Case::LongDatabaseAnswer.into()))?;
        refuse_fault(self.guest.write(Va::new(at), &block), Ws2_32Case::TextBufferFreed)?;
        Ok(Step::Done(Answer::fail(WinError::SUCCESS, at)))
    }

    /// 頼みが済んだ。
    fn resumed(&mut self, next: DatabaseNext, reply: Named) -> Result<Flow, Halt> {
        match (next, reply) {
            (DatabaseNext::Looking { name }, Named::Woken) => self.woken(name),
            (DatabaseNext::Fill { record, slot }, Named::Blocks(blocks)) => {
                let at = blocks.and_then(|blocks| blocks.first().copied()).ok_or(Halt::Refused(Ws2_32Case::HeapExhausted.into()))?;
                self.blocks.0.insert((self.thread, slot), at);
                self.fill(&record, at)
            }
            (DatabaseNext::Looking { .. }, Named::Blocks(_)) | (DatabaseNext::Fill { .. }, Named::Woken) => {
                Err(Halt::Broken(sake_core::end::Broken::State("名前の表の続きに、別の頼みの済み方が届いた")))
            }
        }
    }

    /// 引いた口の答え。
    fn service(&mut self, found: Option<Service>) -> Result<Flow, Halt> {
        let Some(Service { names, port, protocol }) = found else { return Ok(nothing(WinError::WSA_NO_DATA)) };
        let (name, aliases) = named(names);
        self.answer(Record::Service { name, aliases, port, protocol: protocol.name().as_bytes().to_vec() }, Slot::Service)
    }

    /// 引いた手順の番号の答え。
    fn protocol(&mut self, found: Option<(&[&str], u8)>) -> Result<Flow, Halt> {
        let Some((names, number)) = found else { return Ok(nothing(WinError::WSA_NO_DATA)) };
        let (name, aliases) = named(names);
        self.answer(Record::Protocol { name, aliases, number: number.into() }, Slot::Protocol)
    }
}

/// 表の名前の並びを、正式な名前と別名に分ける。
fn named(names: &[&str]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut names = names.iter().map(|name| name.as_bytes().to_vec());
    let name = names.next().into_iter().flatten().collect();
    (name, names.collect())
}

/// 名前の表の関数を一つ作る。
macro_rules! database {
    ($(#[$doc:meta])* $name:ident, $args:ty, $start:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Databases<'a>;
            type Ask = NameAsk;
            type Next = DatabaseNext;

            fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
                if state.started == 0 {
                    return Ok(nothing(WinError::WSA_NOT_INITIALISED));
                }
                $start(&mut state, args)
            }

            fn resume(mut state: Self::State<'_>, next: Self::Next, reply: Named) -> Result<Flow, Halt> {
                state.resumed(next, reply)
            }
        }
    };
}
use database;

database!(
    /// `getservbyname(名前, 手順)`。
    GetServByName, (Va, Va), service_by_name
);
database!(
    /// `getservbyport(port, 手順)`。port はネットワークの順の下の 16 ビット。
    GetServByPort, (Number, Va), service_by_port
);
database!(
    /// `getprotobyname(名前)`。
    GetProtoByName, (Va,), protocol_by_name
);
database!(
    /// `getprotobynumber(番号)`。
    GetProtoByNumber, (Number,), protocol_by_number
);

fn service_by_name(state: &mut Databases<'_>, (name, asked): (Va, Va)) -> Result<Flow, Halt> {
    let name = state.name(name)?;
    let asked = state.asked(asked)?;
    let found = name.and_then(|name| service_named(&name, asked.as_deref()));
    state.service(found)
}

fn service_by_port(state: &mut Databases<'_>, (port, asked): (Number, Va)) -> Result<Flow, Halt> {
    let [low, high, ..] = port.0.to_le_bytes();
    let asked = state.asked(asked)?;
    state.service(service_at(u16::from_be_bytes([low, high]), asked.as_deref()))
}

fn protocol_by_name(state: &mut Databases<'_>, (name,): (Va,)) -> Result<Flow, Halt> {
    let found = state.name(name)?.and_then(|name| protocol_named(&name));
    state.protocol(found)
}

fn protocol_by_number(state: &mut Databases<'_>, (number,): (Number,)) -> Result<Flow, Halt> {
    state.protocol(protocol_numbered(number.0))
}

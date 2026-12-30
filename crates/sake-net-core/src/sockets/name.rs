//! `getaddrinfo`。引き方の規則は [`crate::winsock::resolve`]。
//!
//! よその機械の名前は、呼ぶ側が外との通信を引き受けていれば呼ぶ側に引かせ、答えが来るまで呼んだスレッドを止める。引き受けていなければ
//! 引く相手 (DNS) がいないので、Windows 実機で誰も答えない名前 (guest/netname.golden) と同じに WSAHOST_NOT_FOUND を返す。
//! WSAStartup の前と最後の WSACleanup の後は WSANOTINITIALISED で、出力先は変えない。

use kome::ThreadId;
use sake_kernel32_core::handles::NetOwner;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{AddrInfoAt, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::done;
use crate::cases::Ws2_32Case;
use crate::winsock::Machine;
use crate::winsock::resolve::{Entry, Failure, Place, Question, Shape, Stop, Unmeasured, encoded, resolve};

/// 読む名前の上限 (NI_MAXHOST)。
const NAME_LIMIT: usize = 1025;

/// `getaddrinfo` が借りる状態。
pub struct Naming<'a> {
    /// WSAStartup が成功して、まだ WSACleanup で返していない数。
    pub started: u32,
    /// 機械の中の通信の表。
    pub machine: &'a mut Machine<NetOwner>,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 呼ぶ側の答えを待っているスレッドと、その問いの番号。
    pub looking: &'a mut BTreeMap<ThreadId, u64>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// この機械の名前。
    pub host: &'a [u8],
}

/// 外へ頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameAsk {
    /// 通信の表が変わるまで待つ。
    Wait,
    /// 答えのブロックを、この大きさで順にヒープから取る。
    Allocate(Vec<u32>),
}

/// 頼みの済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// 起こされた。
    Woken,
    /// 取ったブロック (一つでも取れなければ `None`)。
    Blocks(Option<Vec<u32>>),
}

impl Ask for NameAsk {
    type Reply = Named;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum NameNext {
    /// 呼ぶ側の答えを待っている。
    Looking {
        /// 答えに付けるもの。
        shape: Shape,
        /// 出力先。
        found: WordOut,
    },
    /// 取ったブロックに答えを並べる。
    Fill {
        /// 答え (後ろの答えから順)。
        entries: Vec<Entry>,
        /// 出力先。
        found: WordOut,
    },
}

/// 一手。
type Flow = Step<NameAsk, NameNext>;

/// Windows の番号。
const fn number_of(failure: Failure) -> WinError {
    match failure {
        Failure::Hints => WinError::WSA_NO_RECOVERY,
        Failure::Family => WinError::WSA_FAMILY_NOT_SUPPORTED,
        Failure::SocketType => WinError::WSA_KIND_NOT_SUPPORTED,
        Failure::Service => WinError::WSA_TYPE_NOT_FOUND,
        Failure::NotFound => WinError::WSA_HOST_NOT_FOUND,
        Failure::Invalid => WinError::WSA_INVALID,
        Failure::NoData => WinError::WSA_NO_DATA,
    }
}

/// 断る答え。戻り値も最後のエラーも同じ番号。
const fn refused(failure: Failure) -> Flow {
    let error = number_of(failure);
    Step::Done(Answer::fail(error, error.number()))
}

/// 確かめていない問いの事例。
const fn case_of(unmeasured: Unmeasured) -> Ws2_32Case {
    match unmeasured {
        Unmeasured::Flags => Ws2_32Case::ResolveHints,
        Unmeasured::OwnName => Ws2_32Case::ResolveOwnName,
        Unmeasured::CompatibleName => Ws2_32Case::ResolveCompatibleName,
    }
}

/// 読み書きできない番地を扱わない使い方にする。
fn pointed<T>(result: Result<T, Halt>) -> Result<T, Halt> {
    refuse_fault(result, Ws2_32Case::ResolveBadPointer)
}

/// 答え `entries` のブロックを取る頼み。
fn allocate(mut entries: Vec<Entry>, found: WordOut) -> Result<Flow, Halt> {
    entries.reverse();
    let sizes = entries.iter().map(|entry| encoded(entry, Place { at: 0, next: 0 }, found.width()).and_then(|block| u32::try_from(block.len()).ok())).collect::<Option<Vec<u32>>>();
    let sizes = sizes.ok_or(Halt::Refused(Ws2_32Case::HeapExhausted.into()))?;
    Ok(Step::Ask(NameAsk::Allocate(sizes), NameNext::Fill { entries, found }))
}

impl Naming<'_> {
    /// `text` の指す文字列。0 なら `None`。
    fn given(&mut self, text: Va) -> Result<Option<Vec<u8>>, Halt> {
        if text.get() == 0 {
            return Ok(None);
        }
        let read = pointed(self.guest.c_string(text, NAME_LIMIT))?;
        read.map(Some).ok_or(Halt::Refused(Ws2_32Case::ResolveLongName.into()))
    }

    /// 引き方の ADDRINFOA を 32 ビットの八つの語にする (NULL は全て 0)。64 ビットの番地の欄は、0 でなければ 0 でない語にする。
    fn hints(&mut self, at: AddrInfoAt) -> Result<[u32; 8], Halt> {
        if at.at().get() == 0 {
            return Ok([0; 8]);
        }
        match at.width() {
            Word::Narrow => pointed(self.guest.words::<8>(at.at())),
            Word::Wide => {
                let [flags, family, socktype, protocol, length, length_high, name, name_high, address, address_high, next, next_high] = pointed(self.guest.words::<12>(at.at()))?;
                let folded = |low: u32, high: u32| if high == 0 { low } else { u32::MAX };
                Ok([flags, family, socktype, protocol, folded(length, length_high), folded(name, name_high), folded(address, address_high), folded(next, next_high)])
            }
        }
    }

    /// 呼び出しの始め。
    fn start(&mut self, (node, service, hints, found): (Va, Va, AddrInfoAt, WordOut)) -> Result<Flow, Halt> {
        if self.started == 0 {
            let error = WinError::WSA_NOT_INITIALISED;
            return Ok(Step::Done(Answer::fail(error, error.number())));
        }
        let (node, service) = (self.given(node)?, self.given(service)?);
        let hints = self.hints(hints)?;
        pointed(self.guest.write(found.at(), &found.encoded(0)))?;
        match resolve(Question { node: node.as_deref(), service: service.as_deref(), hints }, self.host) {
            Ok(entries) => allocate(entries, found),
            Err(Stop::Unmeasured(unmeasured)) => Err(Halt::Refused(case_of(unmeasured).into())),
            Err(Stop::Failed(failure)) => Ok(refused(failure)),
            Err(Stop::Elsewhere(asked)) => {
                if !self.machine.networked() {
                    return Ok(refused(Failure::NotFound));
                }
                let lookup = self.machine.look_up(asked.name);
                self.looking.insert(self.thread, lookup);
                Ok(Step::Ask(NameAsk::Wait, NameNext::Looking { shape: asked.shape, found }))
            }
        }
    }

    /// 起こされた後。答えがまだなら待ち直す。
    fn woken(&mut self, shape: Shape, found: WordOut) -> Result<Flow, Halt> {
        let lookup = *self.looking.get(&self.thread).ok_or(Halt::Broken(sake_core::end::Broken::State("名前を引く呼び出しの覚えが無い")))?;
        let Some(answer) = self.machine.answer_of(lookup) else { return Ok(Step::Ask(NameAsk::Wait, NameNext::Looking { shape, found })) };
        self.looking.remove(&self.thread);
        match shape.answered(&answer) {
            Ok(entries) => allocate(entries, found),
            Err(failure) => Ok(refused(failure)),
        }
    }

    /// ブロック `blocks` に答えを並べ、先頭を出力先へ書いて 0。
    fn fill(&mut self, entries: &[Entry], blocks: &[u32], found: WordOut) -> Result<Flow, Halt> {
        let mut next = 0;
        for (entry, &at) in entries.iter().zip(blocks) {
            let block = encoded(entry, Place { at, next }, found.width()).ok_or(Halt::Refused(Ws2_32Case::HeapExhausted.into()))?;
            pointed(self.guest.write(Va::new(at), &block))?;
            next = at;
        }
        pointed(self.guest.write(found.at(), &found.encoded(next)))?;
        Ok(Step::Done(done()))
    }
}

/// `getaddrinfo(名前, 口, 引き方, 出力先)`。
///
/// # 契約
/// - 拒む: 確かめていない問いか、読み書きできない番地は `Unsupported`
/// - 後: 始めていなければ WSANOTINITIALISED (出力先は変えない)。断る問いは出力先へ NULL を書いて番号を返し、答えのある問いは
///   ヒープに並べた答えの先頭を出力先へ書いて 0 を返す。どちらも最後のエラーは返り値 @test(sake::guests winaddr::the_default_host_matches_windows)
/// - 後: 外との通信を引き受けていれば、よその機械の名前は呼ぶ側の答えが来るまで呼んだスレッドを止める @test(sake-cli::cli run_talks_to_a_server_outside)
pub struct GetAddrInfo;

impl Operation for GetAddrInfo {
    type Args = (Va, Va, AddrInfoAt, WordOut);
    type State<'a> = Naming<'a>;
    type Ask = NameAsk;
    type Next = NameNext;

    fn start(mut state: Self::State<'_>, args: Self::Args) -> Result<Flow, Halt> {
        state.start(args)
    }

    fn resume(mut state: Self::State<'_>, next: Self::Next, reply: Named) -> Result<Flow, Halt> {
        match (next, reply) {
            (NameNext::Looking { shape, found }, Named::Woken) => state.woken(shape, found),
            (NameNext::Fill { entries, found }, Named::Blocks(Some(blocks))) => state.fill(&entries, &blocks, found),
            (NameNext::Fill { .. }, Named::Blocks(None)) => Err(Halt::Refused(Ws2_32Case::HeapExhausted.into())),
            (NameNext::Looking { .. }, Named::Blocks(_)) | (NameNext::Fill { .. }, Named::Woken) => {
                Err(Halt::Broken(sake_core::end::Broken::State("getaddrinfo の続きに、別の頼みの済み方が届いた")))
            }
        }
    }
}

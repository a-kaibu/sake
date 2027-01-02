//! 辿りが読むもの。アプリの関数があれば、その覚えた答えから読む。

use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use crate::cases::ImagehlpCase;

/// 一度の StackWalk64 で呼ぶ関数の数の上限。
const CALLS: usize = 4096;

/// 読み込んだモジュールを引く口。
pub trait Images {
    /// 番地 `at` を含む、実行ファイルかゲストの DLL の像の基底。
    fn base_at(&self, at: u32) -> Option<u32>;
}

/// アプリの関数に聞くこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Query {
    /// 番地からのバイト。
    Read { at: u64, len: u32 },
    /// 番地の関数の表の項目。
    Table { pc: u64 },
    /// 番地のモジュールの基底。
    Base { pc: u64 },
}

/// 答え。読めなかったメモリは `None`。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Reply {
    Bytes(Option<Vec<u8>>),
    Pointer(u32),
    /// 関数の表の項目。関数が番地を返すバッファは次の呼び出しで書き換わるので、中身を覚える。
    Record(Option<[u8; RECORD]>),
}

/// RUNTIME_FUNCTION の大きさ。
pub(super) const RECORD: usize = 12;

/// `pc` の関数の表の項目を引いた結果。
#[derive(Clone, Copy, Debug)]
pub(super) enum Entry {
    /// アプリの関数の表の関数が無い。
    Unrouted,
    /// 関数が NULL を返した。
    Missing,
    /// 関数が返した項目。
    Found([u8; RECORD]),
}

/// 呼び出しの止まり。
#[derive(Debug)]
pub(super) enum Stop {
    /// 関数を呼ぶ。
    Ask(Query),
    /// 巻き戻しが読めないメモリに触れた。
    Unreadable,
    Halt(Halt),
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Self::Halt(halt)
    }
}

/// アプリの渡した関数と、覚えた答え。
#[derive(Clone, Debug, Save)]
pub(super) struct Callbacks {
    process: u32,
    read: u32,
    table: u32,
    base: u32,
    answers: Vec<(Query, Reply)>,
}

impl Callbacks {
    pub(super) const fn new(process: u32, [read, table, base]: [Va; 3]) -> Self {
        Self { process, read: read.get(), table: table.get(), base: base.get(), answers: Vec::new() }
    }

    fn answer(&self, query: Query) -> Option<&Reply> {
        self.answers.iter().find(|(asked, _)| *asked == query).map(|(_, reply)| reply)
    }

    /// `query` を聞く呼び出し。
    pub(super) fn call(&self, query: Query, word: Word) -> Result<Invoke, Halt> {
        if self.answers.len() >= CALLS {
            return Err(Halt::Refused(ImagehlpCase::EndlessCallbacks.into()));
        }
        // 番地は 64 ビットの引数。32 ビットの関数へは下の語から二つで渡す。
        let wide = |value: u64| match word {
            Word::Narrow => vec![Argument::Value(sake_num::low_word(value)), Argument::Value(sake_num::low_word(value >> 32))],
            Word::Wide => vec![Argument::LongPtr(value)],
        };
        let mut args = vec![Argument::Value(self.process)];
        let target = match query {
            Query::Read { at, len } => {
                args.extend(wide(at));
                args.extend([Argument::Block(vec![0; sake_num::host_len(len)]), Argument::Value(len), Argument::Block(vec![0; 4])]);
                self.read
            }
            Query::Table { pc } => {
                args.extend(wide(pc));
                self.table
            }
            Query::Base { pc } => {
                args.extend(wide(pc));
                self.base
            }
        };
        Ok(Invoke { target, args })
    }

    /// `query` の呼び出しが戻った。
    pub(super) fn answered(&mut self, guest: &mut Guest<'_>, query: Query, reply: &Returned) -> Result<(), Halt> {
        let answer = match query {
            Query::Read { len, .. } => {
                let bytes = reply.blocks.first().filter(|bytes| bytes.len() == sake_num::host_len(len));
                Reply::Bytes(bytes.filter(|_| reply.value != 0).cloned())
            }
            Query::Table { .. } if reply.value == 0 => Reply::Record(None),
            Query::Table { .. } => Reply::Record(Some(guest.read(Va::new(reply.value))?)),
            Query::Base { .. } => Reply::Pointer(reply.value),
        };
        self.answers.push((query, answer));
        Ok(())
    }
}

/// 辿りの読み口。
pub(super) struct Source<'c, 'g, I> {
    pub(super) callbacks: &'c Callbacks,
    pub(super) images: &'c I,
    pub(super) guest: Guest<'g>,
}

impl<I: Images> Source<'_, '_, I> {
    /// 番地 `at` からの `len` バイト。読めなければ `None`。
    pub(super) fn bytes(&mut self, at: u64, len: u32) -> Result<Option<Vec<u8>>, Stop> {
        if self.callbacks.read == 0 {
            let Ok(low) = u32::try_from(at) else { return Ok(None) };
            return match self.guest.read_vec(Va::new(low), sake_num::host_len(len)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(Halt::Fault(_)) => Ok(None),
                Err(halt) => Err(halt.into()),
            };
        }
        let query = Query::Read { at, len };
        match self.callbacks.answer(query) {
            Some(Reply::Bytes(bytes)) => Ok(bytes.clone()),
            Some(Reply::Pointer(_) | Reply::Record(_)) | None => Err(Stop::Ask(query)),
        }
    }

    /// `pc` の関数の表の項目を、アプリの関数に聞く。
    pub(super) fn table(&self, pc: u64) -> Result<Entry, Stop> {
        if self.callbacks.table == 0 {
            return Ok(Entry::Unrouted);
        }
        let query = Query::Table { pc };
        match self.callbacks.answer(query) {
            Some(Reply::Record(Some(record))) => Ok(Entry::Found(*record)),
            Some(Reply::Record(None)) => Ok(Entry::Missing),
            Some(Reply::Bytes(_) | Reply::Pointer(_)) | None => Err(Stop::Ask(query)),
        }
    }

    /// アプリの基底の関数があれば、`pc` のモジュールの基底。無ければ `None`。
    pub(super) fn module(&self, pc: u64) -> Result<Option<u32>, Stop> {
        if self.callbacks.base == 0 {
            return Ok(None);
        }
        let query = Query::Base { pc };
        match self.callbacks.answer(query) {
            Some(Reply::Pointer(value)) => Ok(Some(*value)),
            Some(Reply::Bytes(_) | Reply::Record(_)) | None => Err(Stop::Ask(query)),
        }
    }
}

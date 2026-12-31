//! ファイルを読んで答える CryptQueryObject。

use core::marker::PhantomData;

use sake_kernel32_core::files::chars::Chars;
use sake_save::Save;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winfiles::directories::Directories;
use sake_winfiles::path::reading::read_path;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{CONTENT, ENCODING, FORMAT, Found, find, reads_binary};
use crate::store::{Crypt32Case, Opening, Store, put, refused, write_out};

#[cfg(test)]
mod tests;

/// CERT_QUERY_OBJECT_FILE。
const FILE_OBJECT: u32 = 1;

/// 関数の借りる口。`D` は DLL の状態 (実行の文脈に、その DLL の crate で口を付けるための印)。
pub trait Inquirer<D> {
    /// 呼んだプロセスのメモリと、名前を読む今のディレクトリ。
    fn names(&mut self) -> &mut dyn Directories;
    /// 開いたものと渡したもの。
    fn store(&mut self) -> &mut Store;
}

/// 出力の番地 (NULL は書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Outputs {
    encoding: Va,
    content: Va,
    format: Va,
    store: HandleOut,
    message: HandleOut,
    context: HandleOut,
}

/// 全ての出力に書く値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Values {
    encoding: u32,
    content: u32,
    format: u32,
    store: u32,
    message: u32,
}

/// ファイルを読むのを待つ CryptQueryObject。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 求めた種類。
    contents: u32,
    outputs: Outputs,
}

/// 出力 `out` (NULL でなければ) に、ハンドルか番地 `value` を書く。
fn put_handle(guest: &mut Guest<'_>, out: HandleOut, value: u32) -> Result<(), Halt> {
    if out.at().get() == 0 {
        return Ok(());
    }
    write_out(guest, out.at(), &out.encoded(value))
}

/// 全ての出力に値を書く。CERT_CONTEXT の出力はいつも NULL。
fn write_all(names: &mut dyn Directories, outputs: Outputs, values: Values) -> Result<(), Halt> {
    let mut guest = names.guest();
    put(&mut guest, outputs.encoding, values.encoding)?;
    put(&mut guest, outputs.content, values.content)?;
    put(&mut guest, outputs.format, values.format)?;
    put_handle(&mut guest, outputs.store, values.store)?;
    put_handle(&mut guest, outputs.message, values.message)?;
    put_handle(&mut guest, outputs.context, 0)
}

/// `message` を `what` として開いたハンドル。出力 `out` が NULL なら開かずに 0。
fn opened(store: &mut Store, out: HandleOut, what: Opening, message: &[u8]) -> Result<u32, Halt> {
    if out.at().get() == 0 {
        return Ok(0);
    }
    store.open(what, message).ok_or(refused(Crypt32Case::HandlesExhausted))
}

/// `CryptQueryObject(対象の種類, 対象, 求める種類, 求める形, 指定, 出力…)`。
#[derive(Clone, Copy, Debug)]
pub struct QueryObject<D>(PhantomData<D>);

impl<D: 'static> Operation for QueryObject<D> {
    type State<'a> = &'a mut dyn Inquirer<D>;
    type Args = (Flags, Va, Flags, Flags, Flags, Va, Va, Va, HandleOut, HandleOut, HandleOut);
    type Ask = ReadWhole;
    type Next = Waiting;

    fn start(state: Self::State<'_>, (kind, object, contents, formats, flags, encoding, content, format, store, message, context): Self::Args) -> Result<Step<ReadWhole, Waiting>, Halt> {
        if kind.0 != FILE_OBJECT || flags.0 != 0 {
            return Err(refused(Crypt32Case::UnreadObject));
        }
        if !reads_binary(formats.0) {
            return Ok(Step::Done(Answer::fail(WinError::CRYPT_NO_MATCH, 0)));
        }
        let Ok((path, _)) = read_path(state.names(), object, Chars::Wide)? else { return Err(refused(Crypt32Case::UnopenableFile)) };
        let outputs = Outputs { encoding, content, format, store, message, context };
        Ok(Step::Ask(ReadWhole { path, writers: Writers::Allowed }, Waiting { contents: contents.0, outputs }))
    }

    fn resume(state: Self::State<'_>, waiting: Waiting, read: Result<Vec<u8>, Unread>) -> Result<Step<ReadWhole, Waiting>, Halt> {
        let Waiting { contents, outputs } = waiting;
        let found = match &read {
            Ok(file) => find(file, contents),
            Err(Unread::Missing | Unread::Empty) => Found::Absent,
            Err(Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => {
                return Err(refused(Crypt32Case::UnopenableFile));
            }
        };
        match found {
            Found::Signed(signed) => {
                let store = opened(state.store(), outputs.store, Opening::Store, signed)?;
                let message = opened(state.store(), outputs.message, Opening::Message, signed)?;
                write_all(state.names(), outputs, Values { encoding: ENCODING, content: CONTENT, format: FORMAT, store, message })?;
                Ok(Step::Done(Answer::fail(WinError::SUCCESS, 1)))
            }
            Found::Absent => {
                write_all(state.names(), outputs, Values::default())?;
                Ok(Step::Done(Answer::fail(WinError::CRYPT_NO_MATCH, 0)))
            }
            Found::Unread => Err(refused(Crypt32Case::UnreadContent)),
        }
    }
}

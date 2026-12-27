//! CryptQueryObject と、開いたものを閉じる関数。ファイルの中身の調べ方は [`sake_crypt32_core::query`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake_kernel32::file::answer_whole;
use sake_kernel32::folders::{Chars, Named};
use sake::win::leaf::{Finished, called};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_crypt32_core::msg::{self, Refused, Request};
use sake_kernel32_core::word::Word;
use sake_crypt32_core::query::{self, Found};
use sake_save::Save;

use super::cases::Crypt32Case;
use super::{Crypt32, TABLES, needs};
use sake::win::api::Dll;

/// ファイルを開き、読み、閉じる関数。
pub static APIS: [Api; 4] = [
    api!(Crypt32, "CryptMsgGetParam", portable msg_get_param),
    api!(Crypt32, "CryptQueryObject", portable query_object),
    api!(Crypt32, "CryptMsgClose", portable msg_close),
    api!(Crypt32, "CertCloseStore", portable store_close),
];

/// CERT_QUERY_OBJECT_FILE。
const FILE_OBJECT: u32 = 1;

/// CryptQueryObject の出力の番地 (NULL は書かない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Outputs {
    #[save(1)]
    encoding: u32,
    #[save(2)]
    content: u32,
    #[save(3)]
    format: u32,
    #[save(4)]
    store: u32,
    #[save(5)]
    message: u32,
    #[save(6)]
    context: u32,
}

/// 読んでいるファイルを待つ CryptQueryObject。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Waiting {
    /// 呼ばれた関数の行。
    #[save(1)]
    api: &'static Api,
    /// 求めた種類。
    #[save(2)]
    contents: u32,
    #[save(3)]
    outputs: Outputs,
}

/// 開いたものの持つ署名の PKCS#7。
#[derive(Debug, Default, Save)]
pub(super) struct Opened {
    /// 渡したハンドルの数。
    #[save(1)]
    made: u32,
    /// 閉じていない HCRYPTMSG と、そのメッセージ。
    #[save(2)]
    messages: sake_ordered::BTreeMap<u32, Vec<u8>>,
    /// 閉じていない HCERTSTORE と、その証明書の入ったメッセージ。
    #[save(3)]
    stores: sake_ordered::BTreeMap<u32, Vec<u8>>,
}

impl Opened {
    /// 開いている入れ物 `handle` のメッセージ。
    pub(super) fn store(&self, handle: u32) -> Option<&[u8]> {
        self.stores.get(&handle).map(Vec::as_slice)
    }

    fn next(&mut self) -> Result<u32, End> {
        let handle = query::handle(self.made).ok_or(state("crypt32 のハンドルが尽きた"))?;
        self.made = self.made.checked_add(1).ok_or(state("crypt32 のハンドルが尽きた"))?;
        Ok(handle)
    }
}

/// 出力 `at` (NULL でなければ) に `value` を書く。
pub(super) fn put(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, at: u32, value: u32) -> Result<(), End> {
    if at == 0 {
        return Ok(());
    }
    match abi::write_u32(ctx.process(), ctx.env(), Va::new(at), value).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, Crypt32Case::UnwritableOut)),
    }
}

/// 動いているプログラムの番地の幅。
pub(super) const fn width(ctx: &Ctx<'_, '_, Crypt32>) -> Word {
    if ctx.view().is_wide() { Word::Wide } else { Word::Narrow }
}

/// 出力 `at` (NULL でなければ) に、番地の幅のハンドルか番地 `value` を書く。
fn put_handle(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, at: u32, value: u32) -> Result<(), End> {
    if at == 0 {
        return Ok(());
    }
    let wide = u64::from(value).to_le_bytes();
    let written = wide.get(..sake::guest::host_len(width(ctx).size())).ok_or(state("ハンドルの幅"))?;
    match abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), written).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(api, Crypt32Case::UnwritableOut)),
    }
}

/// 全ての出力に値を書く。
fn write_all(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, outputs: Outputs, values: [u32; 6]) -> Result<(), End> {
    let Outputs { encoding, content, format, store, message, context } = outputs;
    let [encoded, contents, formats, stores, messages, contexts] = values;
    for (at, value) in [(encoding, encoded), (content, contents), (format, formats)] {
        put(ctx, api, at, value)?;
    }
    for (at, value) in [(store, stores), (message, messages), (context, contexts)] {
        put_handle(ctx, api, at, value)?;
    }
    Ok(())
}

/// 見つからないときの答え (出力は 0)。
fn absent(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, outputs: Outputs) -> Result<Answered, End> {
    write_all(ctx, api, outputs, [0; 6])?;
    Ok(Answered { value: 0, error: WinError::CRYPT_NO_MATCH })
}

/// 読んだ中身 `file` から答える。
fn answer(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, file: &[u8], waiting: Waiting) -> Result<Answered, End> {
    let message = match query::find(file, waiting.contents) {
        Found::Signed(message) => message,
        Found::Absent => return absent(ctx, api, waiting.outputs),
        Found::Unread => return Err(unsupported(api, Crypt32Case::UnreadContent)),
    };
    let outputs = waiting.outputs;
    let mut handles = [0, 0];
    let opened = &mut ctx.dll_mut().opened;
    if outputs.store != 0 {
        handles[0] = opened.next()?;
        opened.stores.insert(handles[0], message.to_vec());
    }
    if outputs.message != 0 {
        handles[1] = opened.next()?;
        opened.messages.insert(handles[1], message.to_vec());
    }
    let [store, msg] = handles;
    write_all(ctx, api, outputs, [query::ENCODING, query::CONTENT, query::FORMAT, store, msg, 0])?;
    Ok(Answered { value: 1, error: WinError::SUCCESS })
}

/// CryptQueryObject。
type Arguments = (Flags, Va, Flags, Flags, Flags, Va, Va, Va, Va, Va, Va);

fn query_object(ctx: &mut Ctx<'_, '_, Crypt32>, (kind, object, contents, formats, flags, encoding, content, format, store, msg, context): Arguments) -> Result<Reply, End> {
    const API: &str = "CryptQueryObject";
    if kind.0 != FILE_OBJECT || flags.0 != 0 {
        return Err(unsupported(API, Crypt32Case::UnreadObject));
    }
    let outputs = Outputs { encoding: encoding.get(), content: content.get(), format: format.get(), store: store.get(), message: msg.get(), context: context.get() };
    if !query::reads_binary(formats.0) {
        return ctx.fail(WinError::CRYPT_NO_MATCH, 0);
    }
    let path = match needs::read_path(ctx, API, object.get(), Chars::Wide)? {
        Named::Path(path) => path,
        Named::Fail(_) => return Err(unsupported(API, Crypt32Case::UnopenableFile)),
        Named::Raise(reply) => return Ok(reply),
    };
    let waiting = Waiting { api: called(TABLES, API)?, contents: contents.0, outputs };
    let answered = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().reads.insert(io, waiting);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Crypt32), answer: None }));
        }
        Ok(Started::Missing | Started::Empty) => absent(ctx, API, outputs)?,
        Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => {
            return Err(unsupported(API, Crypt32Case::UnopenableFile));
        }
    };
    ctx.fail(answered.error, answered.value)
}

/// ファイルを読み終えた CryptQueryObject の答え。
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Crypt32>, finished: Finished<'_>) -> Result<Answered, End> {
    let waiting = ctx.dll_mut().reads.remove(&finished.io).ok_or(state("登録の無い crypt32 の読み込み"))?;
    let api = waiting.api.name;
    let ends = (state("crypt32 が読んでいるファイルが表に無い"), unsupported(api, Crypt32Case::UnopenableFile));
    answer_whole(ctx, finished, ends, |ctx, bytes| answer(ctx, api, bytes, waiting))
}

/// CryptMsgGetParam。`data` が NULL なら大きさだけを返し、足りない大きさなら大きさを書いて ERROR_MORE_DATA。
fn msg_get_param(ctx: &mut Ctx<'_, '_, Crypt32>, (handle, kind, index, data, size): (Va, Flags, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CryptMsgGetParam";
    let message = ctx.dll().opened.messages.get(&handle.get()).ok_or(unsupported(API, Crypt32Case::UnknownHandle))?;
    let value = match msg::param(message, Request { kind: kind.0, index: index.0, base: data.get(), word: width(ctx) }) {
        Ok(value) => value,
        Err(Refused::Index) => return ctx.fail(WinError::CRYPT_INVALID_INDEX, 0),
        Err(Refused::Kind) => return ctx.fail(WinError::CRYPT_INVALID_MSG_TYPE, 0),
        Err(Refused::Unread) => return Err(unsupported(API, Crypt32Case::UnreadParameter)),
    };
    let needed = u32::try_from(value.len()).map_err(|_| state("32 ビットに収まらない CryptMsgGetParam の値"))?;
    if data.get() != 0 {
        let Ok(room) = abi::read_value::<u32>(ctx.process(), ctx.env(), size).or_fault()? else {
            return Err(unsupported(API, Crypt32Case::UnwritableOut));
        };
        if room < needed {
            put(ctx, API, size.get(), needed)?;
            return ctx.fail(WinError::MORE_DATA, 0);
        }
        if abi::write_bytes(ctx.process(), ctx.env(), data, &value).or_fault()?.is_err() {
            return Err(unsupported(API, Crypt32Case::UnwritableOut));
        }
    }
    put(ctx, API, size.get(), needed)?;
    Ok(Reply::Return(1))
}

/// CryptMsgClose。NULL は閉じるものが無いので成功。
fn msg_close(ctx: &mut Ctx<'_, '_, Crypt32>, (handle,): (Va,)) -> Result<Reply, End> {
    if handle.get() != 0 && ctx.dll_mut().opened.messages.remove(&handle.get()).is_none() {
        return Err(unsupported("CryptMsgClose", Crypt32Case::UnknownHandle));
    }
    Ok(Reply::Return(1))
}

/// CertCloseStore。NULL は閉じるものが無いので成功。
fn store_close(ctx: &mut Ctx<'_, '_, Crypt32>, (handle, flags): (Va, Flags)) -> Result<Reply, End> {
    if flags.0 != 0 {
        return Err(unsupported("CertCloseStore", Crypt32Case::UnreadObject));
    }
    if handle.get() != 0 && ctx.dll_mut().opened.stores.remove(&handle.get()).is_none() {
        return Err(unsupported("CertCloseStore", Crypt32Case::UnknownHandle));
    }
    Ok(Reply::Return(1))
}

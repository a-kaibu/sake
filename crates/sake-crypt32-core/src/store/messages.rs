//! 開いたメッセージを読み、開いたものを閉じる関数。

use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Crypt32Case, View, put, refused, word_at, write_out};
use crate::msg::{self, Refused, Request};

#[cfg(test)]
mod tests;

/// `CryptMsgGetParam(メッセージ, 種類, 番号, 出力, 大きさ)`。`data` が NULL なら大きさだけを返し、足りない大きさなら大きさを書いて ERROR_MORE_DATA。
///
/// # 契約
/// - 拒む: 渡していないハンドル、読み方を測っていない種類か中身、読めないか書けない番地は `Refused`
/// - 後: 無い番号と知らない種類は FALSE とそのエラー @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn msg_get_param(mut view: View<'_>, (handle, Flags(kind), Flags(index), data, size): (Va, Flags, Flags, Va, Va)) -> Result<Answer, Halt> {
    let message = view.state.messages.get(&handle.get()).ok_or_else(|| refused(Crypt32Case::UnknownHandle))?;
    let value = match msg::param(message, Request { kind, index, base: data.get(), word: view.word }) {
        Ok(value) => value,
        Err(Refused::Index) => return Ok(Answer::fail(WinError::CRYPT_INVALID_INDEX, 0)),
        Err(Refused::Kind) => return Ok(Answer::fail(WinError::CRYPT_INVALID_MSG_TYPE, 0)),
        Err(Refused::Unread) => return Err(refused(Crypt32Case::UnreadParameter)),
    };
    answer_bytes(&mut view, &value, (data, size))
}

/// 値 `value` を大きさ `size` の入れ物 `data` に答える。
pub(super) fn answer_bytes(view: &mut View<'_>, value: &[u8], (data, size): (Va, Va)) -> Result<Answer, Halt> {
    let needed = sake_num::len32(value.len()).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
    if data.get() != 0 {
        if word_at(&mut view.guest, size)? < needed {
            put(&mut view.guest, size, needed)?;
            return Ok(Answer::fail(WinError::MORE_DATA, 0));
        }
        write_out(&mut view.guest, data, value)?;
    }
    put(&mut view.guest, size, needed)?;
    Ok(Answer::new(1))
}

/// `CryptMsgClose(メッセージ)`。NULL は閉じるものが無いので成功。
///
/// # 契約
/// - 拒む: 渡していないハンドルは `Refused`
/// - 後: 閉じて TRUE @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn msg_close(view: View<'_>, (handle,): (Va,)) -> Result<Answer, Halt> {
    if handle.get() != 0 && view.state.messages.remove(&handle.get()).is_none() {
        return Err(refused(Crypt32Case::UnknownHandle));
    }
    Ok(Answer::new(1))
}

/// `CertCloseStore(入れ物, 旗)`。NULL は閉じるものが無いので成功。
///
/// # 契約
/// - 拒む: 旗か渡していないハンドルは `Refused`
/// - 後: 閉じて TRUE @test(sake::guests sigcert::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn store_close(view: View<'_>, (handle, Flags(flags)): (Va, Flags)) -> Result<Answer, Halt> {
    if flags != 0 {
        return Err(refused(Crypt32Case::UnreadObject));
    }
    if handle.get() != 0 && view.state.stores.remove(&handle.get()).is_none() {
        return Err(refused(Crypt32Case::UnknownHandle));
    }
    Ok(Answer::new(1))
}

//! `NCryptEncrypt` と `NCryptDecrypt`。

use sake_cng_core::ncrypt::Flagged;
use sake_cng_core::ncrypt::crypt::{Crypting, Direction, Gate, Given, OaepInfo, dangling_label};
use sake_cng_core::storage::NULL_REF;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::PaddingAt;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{NcryptCase, ObjectHandle, View, answered, on_key_status, refused};
use crate::cng_guest::{pointers, room, seed};
use crate::random::Stream;

#[cfg(test)]
mod tests;

/// `NCryptEncrypt` と `NCryptDecrypt` の引数 (鍵、入力、大きさ、padding info、出力先、大きさ、要る大きさの出力先、旗)。
pub type CryptArguments = (ObjectHandle, Va, Capacity, PaddingAt, Va, Capacity, Va, Flags);

/// `NCryptEncrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn encrypt(view: View<'_>, arguments: CryptArguments) -> Result<Answer, Halt> {
    crypt(view, Direction::Encrypt, arguments)
}

/// `NCryptDecrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn decrypt(view: View<'_>, arguments: CryptArguments) -> Result<Answer, Halt> {
    crypt(view, Direction::Decrypt, arguments)
}

/// 暗号化と復号の共通の道。
///
/// # 契約
/// - 拒む: 読めないもの、[`sake_cng_core::ncrypt::NcryptKeys::crypt`] の拒むもの、測っていない旗と padding info の組、書けない出力先は
///   `Refused`
/// - 後: [`sake_cng_core::ncrypt::crypt`] の順の答えを書く。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
fn crypt(mut view: View<'_>, direction: Direction, (ObjectHandle(handle), input, input_length, padding, out, length, result, Flags(flags)): CryptArguments) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredCrypt);
    let unmeasured = || refused(NcryptCase::UnmeasuredCrypt);
    let (width, padding) = (padding.width(), padding.at());
    // NCRYPT_PAD_CIPHER_FLAG の padding info は別の構造体で、x64 の Windows は他の構造体を渡すと落ちる。
    if width == Word::Wide && padding.get() != 0 && flags & 0x10 != 0 {
        return Err(unmeasured());
    }
    let info = match state.keys.gate(Flagged { handle, flags }, padding.get() != 0) {
        Gate::Refused { status, on_key } => return Ok(on_key_status(status, on_key)),
        Gate::Unmeasured => return Err(unmeasured()),
        Gate::Unread if padding.get() == 0 => Given::Null,
        Gate::Unread => Given::Unread,
        Gate::Oaep => {
            let fields = pointers(width);
            let name = cng.pointer_at(padding, width)?;
            let label = cng.pointer_at(Va::new(fields.after_one(padding.get())), width)?;
            let size = Capacity(cng.word_at(Va::new(fields.after_two(padding.get())))?);
            if label.get() == 0 && size.0 != 0 {
                return Ok(on_key_status(dangling_label(flags).ok_or_else(unmeasured)?, true));
            }
            let hash = cng.name_at(name)?;
            Given::Oaep(OaepInfo { hash, label: cng.bytes_at(label, size)? })
        }
    };
    if result.get() == 0 || input.get() == 0 {
        return Ok(on_key_status(NULL_REF, true));
    }
    let input = cng.bytes_at(input, input_length)?;
    let seed = match direction {
        Direction::Encrypt => seed(Stream::KeyStorage, &mut state.randoms),
        Direction::Decrypt => [0; 32],
    };
    let request = Crypting { direction, flags, input: &input, info: &info, room: room(out, length) };
    let answer = state.keys.crypt(handle, request, seed).ok_or_else(unmeasured)?;
    answered(&mut cng, answer, (out, result))
}

//! `NCryptEncrypt` と `NCryptDecrypt`。

use sake_advapi32_core::random::Stream;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::PaddingAt;
use sake::win::word::Word;
use sake::win::Reply;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake_cng_core::ncrypt::crypt::{Crypting, Direction, Gate, Given, OaepInfo, dangling_label};
use sake_cng_core::ncrypt::Flagged;
use sake_cng_core::storage::NULL_REF;

use super::{answered, on_key_status, refusal};
use crate::cng_guest::{bytes_at, name_at, pointer_at, pointers, room, seed, word_at};
use crate::ncrypt::cases::NcryptCase;
use crate::ncrypt::{Ncrypt, ObjectHandle};

/// `NCryptEncrypt` と `NCryptDecrypt` の引数 (鍵、入力、大きさ、padding info、出力先、大きさ、要る大きさの出力先、旗)。
type CryptArguments = (ObjectHandle, Va, Capacity, PaddingAt, Va, Capacity, Va, Flags);

/// `NCryptEncrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
pub(in crate::ncrypt) fn encrypt(ctx: &mut Ctx<'_, '_, Ncrypt>, arguments: CryptArguments) -> Result<Reply, End> {
    crypt(ctx, Direction::Encrypt, arguments)
}

/// `NCryptDecrypt(鍵, 入力, 大きさ, padding info, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 後: [`crypt`] @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
pub(in crate::ncrypt) fn decrypt(ctx: &mut Ctx<'_, '_, Ncrypt>, arguments: CryptArguments) -> Result<Reply, End> {
    crypt(ctx, Direction::Decrypt, arguments)
}

/// 暗号化と復号の共通の道。
///
/// # 契約
/// - 拒む: 読めないもの、[`sake_cng_core::ncrypt::NcryptKeys::crypt`] の拒むもの、測っていない旗と padding info の組、書けない出力先は
///   `Unsupported`
/// - 後: [`sake_cng_core::ncrypt::crypt`] の順の答えを書く。鍵のハンドルなら最後のエラーは 0 @test(sake::guests ncryptcrypt::the_default_host_matches_windows)
fn crypt(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    direction: Direction,
    (ObjectHandle(handle), input, input_length, padding, out, length, result, Flags(flags)): CryptArguments,
) -> Result<Reply, End> {
    let api = match direction {
        Direction::Encrypt => "NCryptEncrypt",
        Direction::Decrypt => "NCryptDecrypt",
    };
    let unmeasured = refusal(api, NcryptCase::UnmeasuredCrypt);
    let (width, padding) = (padding.width(), padding.at());
    // NCRYPT_PAD_CIPHER_FLAG の padding info は別の構造体で、x64 の Windows は他の構造体を渡すと落ちる。
    if width == Word::Wide && padding.get() != 0 && flags & 0x10 != 0 {
        return Err(unmeasured.end());
    }
    let info = match ctx.dll().keys.gate(Flagged { handle, flags }, padding.get() != 0) {
        Gate::Refused { status, on_key } => return on_key_status(ctx, status, on_key),
        Gate::Unmeasured => return Err(unmeasured.end()),
        Gate::Unread if padding.get() == 0 => Given::Null,
        Gate::Unread => Given::Unread,
        Gate::Oaep => {
            let fields = pointers(width);
            let name = pointer_at(ctx, unmeasured, padding, width)?;
            let label = pointer_at(ctx, unmeasured, Va::new(fields.after_one(padding.get())), width)?;
            let size = Capacity(word_at(ctx, unmeasured, Va::new(fields.after_two(padding.get())))?);
            if label.get() == 0 && size.0 != 0 {
                let status = dangling_label(flags).ok_or(unmeasured.end())?;
                return on_key_status(ctx, status, true);
            }
            let hash = name_at(ctx, unmeasured, name)?;
            Given::Oaep(OaepInfo { hash, label: bytes_at(ctx, unmeasured, label, size)? })
        }
    };
    if result.get() == 0 || input.get() == 0 {
        return on_key_status(ctx, NULL_REF, true);
    }
    let input = bytes_at(ctx, unmeasured, input, input_length)?;
    let seed = match direction {
        Direction::Encrypt => seed(Stream::KeyStorage, &mut ctx.dll_mut().randoms),
        Direction::Decrypt => [0; 32],
    };
    let request = Crypting { direction, flags, input: &input, info: &info, room: room(out, length) };
    let answer = ctx.dll().keys.crypt(handle, request, seed).ok_or(unmeasured.end())?;
    answered(ctx, unmeasured, answer, (out, result))
}

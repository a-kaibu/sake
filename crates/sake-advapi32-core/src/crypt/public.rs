//! RSA の公開鍵の CryptImportKey・CryptExportKey・CryptVerifySignatureA・CryptVerifySignatureW。計算は [`crate::public_key`]。
//! 答えの表は guest/cryptrsa.golden (Windows 実機)。

use sake_winapi::args::{Capacity, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::provider::Suite;
use super::state::{AnyKey, Held};
use super::{Crypto, Receiver, Room, Stop, TRUE, finish, length_of, refusal, unmeasured};
use crate::cases::Advapi32Case;
use crate::key::Refused;
use crate::public_key::{Export, RsaPublic, Signed, export_request, import_flags, wide_refused_header, wide_short_header};

#[cfg(test)]
mod tests;

/// 測っていない公開鍵の並びと旗。
fn other() -> Stop {
    unmeasured(Advapi32Case::OtherPublicKey)
}

/// 公開鍵の断り `refused` の終わり方。
fn refused_key(refused: Refused) -> Stop {
    refusal(refused, Advapi32Case::OtherPublicKey)
}

/// `CryptImportKey(提供者, 並び, 大きさ, 包んだ鍵, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、Base の提供者の長すぎる鍵交換の鍵でない読み込み、鍵で包んだ並び、[`RsaPublic::import`] の測っていない並びと旗
/// - 後: 公開鍵のハンドルを書いて TRUE。最後のエラーはプロセスの最初の成功だけが 0 にする。提供者・並び・大きさ 0・
///   受け取り先の NULL は ERROR_INVALID_PARAMETER で、並びと旗の断りはその番号で FALSE (受け取り先は変えない)。Base の提供者は 1024 ビットより長い鍵交換の鍵を NTE_BAD_LEN で断る
///   @test(an_exported_key_imports_again) @test(sake::guests cryptrsa::the_default_host_matches_windows) @test(sake::guests cryptaessig::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_import_key(crypto: Crypto<'_>, args: (Hcrypt, Va, Capacity, Hcrypt, Flags, WordOut)) -> Result<Answer, Halt> {
    finish(import(crypto, args))
}

/// [`crypt_import_key`] の中身。
fn import(mut crypto: Crypto<'_>, (provider, data, size, unwrap, flags, out): (Hcrypt, Va, Capacity, Hcrypt, Flags, WordOut)) -> Result<Answer, Stop> {
    let suite = crypto.state.provider(provider)?;
    if data.get() == 0 || size.0 == 0 || out.at().get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if unwrap.0 != 0 {
        return Err(unmeasured(Advapi32Case::WrappedKey));
    }
    import_flags(flags.0).map_err(refused_key)?;
    let blob = crypto.bytes(data, size.0)?;
    let key = RsaPublic::import(&blob);
    if suite == Suite::Base {
        // Base の提供者は、長すぎる鍵交換の鍵を断ることだけを測った。
        return Err(match key {
            Ok(key) if suite.too_long(key.algorithm, key.bits) => Stop::Told(WinError::BAD_LEN),
            Ok(_) | Err(_) => unmeasured(Advapi32Case::ProviderKey),
        });
    }
    let key = key.map_err(refused_key)?;
    crypto.hand_out_first(out, Held::PublicKey { provider: provider.0, key })
}

/// 書き出す並びと、書き出せないときと足りないときに受け取り先に残すバイト。
struct Exported {
    /// 並び。
    blob: Result<Vec<u8>, Refused>,
    /// 断るときに受け取り先に残すバイト。
    left: Option<[u8; 4]>,
    /// 公開鍵のハンドルか。
    public: bool,
}

/// `CryptExportKey(鍵, 包む鍵, 種類, 旗, 受け取り先, 大きさ)`。
///
/// # 契約
/// - 拒む: 開いていない鍵、RC4 の鍵、鍵で包む書き出し、測っていない種類と旗
/// - 後: 鍵の並びを受け取り先へ渡す。大きさの NULL は ERROR_INVALID_PARAMETER、断りはその番号で FALSE
///   @test(an_exported_key_imports_again) @test(sake::guests cryptrsa::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_export_key(crypto: Crypto<'_>, args: (Hcrypt, Hcrypt, InfoClass, Flags, Va, Va)) -> Result<Answer, Halt> {
    finish(export(crypto, args))
}

/// [`crypt_export_key`] の中身。
fn export(mut crypto: Crypto<'_>, (key, wrap, kind, flags, data, size): (Hcrypt, Hcrypt, InfoClass, Flags, Va, Va)) -> Result<Answer, Stop> {
    let request = Export { kind: kind.0, flags: flags.0 };
    let Exported { blob, left, public } = match crypto.state.key(key)? {
        AnyKey::Public(key) => Exported {
            blob: export_request(request).map(|()| key.blob()),
            left: if crypto.word.is_wide() { wide_refused_header(request) } else { None },
            public: true,
        },
        AnyKey::Private(key) => Exported { blob: key.export(request), left: key.left_behind(request), public: false },
        AnyKey::Symmetric(_) => return Err(other()),
    };
    if size.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let blob = match blob {
        Ok(blob) => blob,
        Err(refused) => {
            if let Some(left) = left
                && data.get() != 0
            {
                crypto.guest.write(data, &left)?;
            }
            return Err(refused_key(refused));
        }
    };
    if wrap.0 != 0 {
        return Err(unmeasured(Advapi32Case::WrappedKey));
    }
    let to = Receiver { data, size };
    if crypto.word.is_wide() && crypto.room(to, length_of(&blob)?)? == Room::Short {
        // x64 の Windows が短い受け取り先に残すバイトは、公開鍵でだけ測った。
        let held = crypto.word(size)?;
        let header = wide_short_header(&blob, held).filter(|_| public).ok_or_else(other)?;
        crypto.guest.write(data, &header)?;
    }
    crypto.deliver(to, &blob)
}

/// 署名の確かめの引数。
type Verify = (Hcrypt, Va, Capacity, Hcrypt, Va, Flags);

/// `CryptVerifySignatureA(ハッシュ, 署名, 大きさ, 鍵, 説明, 旗)` と `CryptVerifySignatureW`。説明は NULL だけを受けるので、文字の幅に依らない。
///
/// # 契約
/// - 拒む: 開いていないハッシュと鍵、RC4 の鍵、説明、測っていない旗、Base の提供者と、種類の違う提供者のハッシュと鍵
/// - 後: ハッシュを終わらせて (値を取り出して) 署名が合えば TRUE (最後のエラーは変えない)、合わなければ NTE_BAD_SIGNATURE で
///   FALSE。署名の NULL は ERROR_INVALID_PARAMETER @test(a_signature_verifies_through_every_handle) @test(sake::guests cryptrsa::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めない署名。
pub fn crypt_verify_signature(crypto: Crypto<'_>, args: Verify) -> Result<Answer, Halt> {
    finish(verify(crypto, args))
}

/// [`crypt_verify_signature`] の中身。
fn verify(mut crypto: Crypto<'_>, (hash, signature, size, key, description, flags): Verify) -> Result<Answer, Stop> {
    crypto.state.verifying(hash, key)?;
    let named = crypto.state.hash(hash)?.1.algorithm().hash();
    let public = match crypto.state.key(key)? {
        AnyKey::Public(public) => public.clone(),
        AnyKey::Private(private) => private.public().ok_or_else(other)?,
        AnyKey::Symmetric(_) => return Err(other()),
    };
    if signature.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if description.get() != 0 {
        return Err(unmeasured(Advapi32Case::SignatureDescription));
    }
    let signature = crypto.bytes(signature, size.0)?;
    let digest = crypto.state.hash(hash)?.1.value();
    let holds = public.verify(Signed { named, digest: &digest, signature: &signature, flags: flags.0 }).map_err(refused_key)?;
    if holds { Ok(Answer::new(TRUE)) } else { Err(Stop::Told(WinError::BAD_SIGNATURE)) }
}

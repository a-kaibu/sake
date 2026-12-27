//! RSA の公開鍵の CryptImportKey・CryptExportKey・CryptVerifySignatureA・CryptVerifySignatureW。計算は
//! [`sake_advapi32_core::public_key`]。答えの表は guest/cryptrsa.golden (Windows 実機)。

use sake::win::portable::WordOut;
use super::digest::Algorithm;
use super::key::refusal;
use super::{Advapi32, AnyKey, Bad, Held, deliver, hand_out_first};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::{Capacity, Flags, Hcrypt, InfoClass};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::public_key::{Export, RsaPublic, Signed, export_request, import_flags, wide_refused_header, wide_short_header};
use sake_cng_core::Hash;
use crate::cases::Advapi32Case;

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む提供者、鍵で包んだ並び、[`RsaPublic::import`] の測っていない並びと旗、読めない並びなら `End`
/// - 後: 公開鍵のハンドルを書いて TRUE。最後のエラーはプロセスの最初の成功だけが 0 にする。提供者・並び・大きさ 0・
///   受け取り先の NULL は ERROR_INVALID_PARAMETER で、並びと旗の断りはその番号で FALSE (受け取り先は変えない)
///   @test(sake::guests cryptrsa::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Va, Capacity, Hcrypt, Flags, WordOut)) -> Result<Reply, End>)]
pub(super) fn crypt_import_key(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (provider, data, size, unwrap, flags, out): (Hcrypt, Va, Capacity, Hcrypt, Flags, WordOut),
) -> Result<Reply, End> {
    const API: &str = "CryptImportKey";
    if !ctx.dll().crypt.is_provider(provider) {
        return Bad::of(provider.0).answer(ctx, API);
    }
    if data.get() == 0 || size.0 == 0 || out.at().get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if unwrap.0 != 0 {
        return Err(unsupported(API, Advapi32Case::WrappedKey));
    }
    if let Err(refused) = import_flags(flags.0) {
        let error = refusal(API, refused, Advapi32Case::OtherPublicKey)?;
        return ctx.fail(error, FALSE);
    }
    let blob = match ctx.read_vec_or_raise(data, sake::guest::host_len(size.0))? {
        Ok(blob) => blob,
        Err(reply) => return Ok(reply),
    };
    match RsaPublic::import(&blob) {
        Ok(key) => hand_out_first(ctx, out, Held::PublicKey { provider: provider.0, key }),
        Err(refused) => {
            let error = refusal(API, refused, Advapi32Case::OtherPublicKey)?;
            ctx.fail(error, FALSE)
        }
    }
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒む鍵、公開鍵でない鍵、鍵で包む書き出し、測っていない種類と旗なら `End`
/// - 後: PUBLICKEYBLOB を [`deliver`] で渡す。大きさの NULL は ERROR_INVALID_PARAMETER、断りはその番号で FALSE
///   @test(sake::guests cryptrsa::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hcrypt, Hcrypt, InfoClass, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn crypt_export_key(
    ctx: &mut Ctx<'_, '_, Advapi32>,
    (key, wrap, kind, flags, data, size): (Hcrypt, Hcrypt, InfoClass, Flags, Va, Va),
) -> Result<Reply, End> {
    const API: &str = "CryptExportKey";
    let request = Export { kind: kind.0, flags: flags.0 };
    let wide = ctx.view().is_wide();
    let mut left = None;
    let mut public = false;
    let exported = match ctx.dll().crypt.any_key(key.0) {
        Ok(AnyKey::Public(key)) => {
            public = true;
            if wide {
                left = wide_refused_header(request);
            }
            export_request(request).map(|()| key.blob())
        }
        Ok(AnyKey::Private(key)) => {
            left = key.left_behind(request);
            key.export(request)
        }
        Ok(AnyKey::Rc4(_)) => return Err(unsupported(API, Advapi32Case::OtherPublicKey)),
        Err(bad) => return bad.answer(ctx, API),
    };
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let blob = match exported {
        Ok(blob) => blob,
        Err(refused) => {
            if let Some(left) = left.filter(|_| data.get() != 0)
                && let Err(reply) = ctx.write_or_raise(data, &left)?
            {
                return Ok(reply);
            }
            let error = refusal(API, refused, Advapi32Case::OtherPublicKey)?;
            return ctx.fail(error, FALSE);
        }
    };
    if wrap.0 != 0 {
        return Err(unsupported(API, Advapi32Case::WrappedKey));
    }
    let Ok(need) = u32::try_from(blob.len()) else {
        return Err(unsupported(API, Advapi32Case::OtherPublicKey));
    };
    if wide && data.get() != 0 {
        let room = match ctx.read_or_raise::<[u8; 4]>(size)? {
            Ok(bytes) => u32::from_le_bytes(bytes),
            Err(reply) => return Ok(reply),
        };
        if room < need {
            // x64 の Windows が短い受け取り先に残すバイトは、公開鍵でだけ測った。
            let header = wide_short_header(&blob, room).filter(|_| public).ok_or(unsupported(API, Advapi32Case::OtherPublicKey))?;
            if let Err(reply) = ctx.write_or_raise(data, &header)? {
                return Ok(reply);
            }
        }
    }
    deliver(ctx, data, size, need, |_| Ok(blob))
}

/// 署名の確かめの引数。
type Verify = (Hcrypt, Va, Capacity, Hcrypt, Va, Flags);

/// `api` (A と W の版) の署名の確かめ。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Verify) -> Result<Reply, End>)]
fn verify(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, (hash, signature, size, key, description, flags): Verify) -> Result<Reply, End> {
    let named = match ctx.dll_mut().crypt.hash(hash.0) {
        Ok(hashing) => match hashing.algorithm() {
            Algorithm::Md5 => Hash::Md5,
            Algorithm::Sha1 => Hash::Sha1,
        },
        Err(bad) => return bad.answer(ctx, api),
    };
    let public = match ctx.dll().crypt.any_key(key.0) {
        Ok(AnyKey::Public(public)) => public.clone(),
        Ok(AnyKey::Private(private)) => match private.public() {
            Some(public) => public,
            None => return Err(unsupported(api, Advapi32Case::OtherPublicKey)),
        },
        Ok(AnyKey::Rc4(_)) => return Err(unsupported(api, Advapi32Case::OtherPublicKey)),
        Err(bad) => return bad.answer(ctx, api),
    };
    if signature.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if description.get() != 0 {
        return Err(unsupported(api, Advapi32Case::SignatureDescription));
    }
    let signature = match ctx.read_vec_or_raise(signature, sake::guest::host_len(size.0))? {
        Ok(signature) => signature,
        Err(reply) => return Ok(reply),
    };
    let digest = match ctx.dll_mut().crypt.hash(hash.0) {
        Ok(hashing) => hashing.value(),
        Err(bad) => return bad.answer(ctx, api),
    };
    match public.verify(Signed { named, digest: &digest, signature: &signature, flags: flags.0 }) {
        Ok(true) => Ok(Reply::Return(TRUE)),
        Ok(false) => ctx.fail(WinError::BAD_SIGNATURE, FALSE),
        Err(refused) => {
            let error = refusal(api, refused, Advapi32Case::OtherPublicKey)?;
            ctx.fail(error, FALSE)
        }
    }
}

/// # 契約
/// - 拒む: [`Bad::answer`] の拒むハッシュと鍵、公開鍵でない鍵、説明、測っていない旗なら `End`
/// - 後: ハッシュを閉じて (値を取り出して) 署名が合えば TRUE (最後のエラーは変えない)、合わなければ NTE_BAD_SIGNATURE で
///   FALSE。署名の NULL は ERROR_INVALID_PARAMETER @test(sake::guests cryptrsa::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Verify) -> Result<Reply, End>)]
pub(super) fn crypt_verify_signature_a(ctx: &mut Ctx<'_, '_, Advapi32>, arguments: Verify) -> Result<Reply, End> {
    verify(ctx, "CryptVerifySignatureA", arguments)
}

/// # 契約
/// - 拒む: [`crypt_verify_signature_a`] と同じ
/// - 後: [`crypt_verify_signature_a`] と同じ (説明は NULL だけを受けるので文字の幅に依らない)
///   @test(sake::guests cryptrsa::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Verify) -> Result<Reply, End>)]
pub(super) fn crypt_verify_signature_w(ctx: &mut Ctx<'_, '_, Advapi32>, arguments: Verify) -> Result<Reply, End> {
    verify(ctx, "CryptVerifySignatureW", arguments)
}

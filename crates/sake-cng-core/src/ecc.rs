//! 楕円曲線 (ECDSA) の鍵の並び、生成、署名と確かめ。

use p256::ecdsa::signature::hazmat::{PrehashVerifier, RandomizedPrehashSigner};

use crate::blob::{CurveUse, ECC_HEADER, Imported, Key, PublicKey, word};
use crate::entropy::Entropy;
use crate::{Curve, INVALID_PARAMETER};

/// 曲線ごとの型で同じ式を書く。
macro_rules! over_curves {
    ($curve:expr, $module:ident => $body:expr) => {
        match $curve {
            Curve::P256 => {
                use p256 as $module;
                $body
            }
            Curve::P384 => {
                use p384 as $module;
                $body
            }
            Curve::P521 => {
                use p521 as $module;
                $body
            }
        }
    };
}

/// 座標の並び `point` (x と y) の SEC1 の形。
fn sec1(point: &[u8]) -> Vec<u8> {
    let mut whole = vec![4];
    whole.extend_from_slice(point);
    whole
}

/// 座標の並び `point` が曲線の上の点。
fn on_curve(curve: Curve, point: &[u8]) -> bool {
    over_curves!(curve, module => module::ecdsa::VerifyingKey::from_sec1_bytes(&sec1(point)).is_ok())
}

/// 秘密の数 `scalar` の点の座標の並び。
fn point_of(curve: Curve, scalar: &[u8]) -> Option<Vec<u8>> {
    over_curves!(curve, module => {
        let key = module::ecdsa::SigningKey::from_slice(scalar).ok()?;
        let point = module::ecdsa::VerifyingKey::from(&key).to_encoded_point(false);
        point.as_bytes().get(1..).map(<[u8]>::to_vec)
    })
}

/// 見出しと座標 (と秘密の数) の並び。
fn blob_of(magic: u32, curve: Curve, parts: &[&[u8]]) -> Option<Vec<u8>> {
    let size = u32::try_from(curve.size()).ok()?;
    let mut blob = [magic.to_le_bytes(), size.to_le_bytes()].concat();
    for part in parts {
        blob.extend_from_slice(part);
    }
    Some(blob)
}

/// 見出しの印と座標の長さが合えば、座標 `coordinates` 個の並び。後ろの余りは読まない。
fn shaped(curve: Curve, magic: u32, blob: &[u8], coordinates: usize) -> Option<&[u8]> {
    let size = curve.size();
    let fits = word(blob, 0) == Some(magic) && word(blob, 4).map(usize::try_from) == Some(Ok(size));
    blob.get(ECC_HEADER..ECC_HEADER.saturating_add(size.saturating_mul(coordinates))).filter(|_| fits)
}

pub(crate) fn import_public(kind: CurveUse, curve: Curve, blob: &[u8]) -> Option<Key> {
    let point = shaped(curve, kind.public_magic(curve), blob, 2).filter(|point| on_curve(curve, point))?;
    let public = blob_of(kind.public_magic(curve), curve, &[point])?;
    Some(Key { public: PublicKey::new(kind.algorithm(curve), public), secret: None })
}

/// 秘密の数と点の並びから鍵を作る。
fn key_of(kind: CurveUse, curve: Curve, point: &[u8], scalar: &[u8]) -> Option<Key> {
    let public = blob_of(kind.public_magic(curve), curve, &[point])?;
    let secret = blob_of(kind.private_magic(curve), curve, &[point, scalar])?;
    Some(Key { public: PublicKey::new(kind.algorithm(curve), public), secret: Some(secret) })
}

pub(crate) fn import_private(kind: CurveUse, curve: Curve, blob: &[u8]) -> Imported {
    let size = curve.size();
    let Some(numbers) = shaped(curve, kind.private_magic(curve), blob, 3) else { return Some(Err(INVALID_PARAMETER)) };
    let (point, scalar) = numbers.split_at_checked(size.saturating_mul(2))?;
    // 秘密の数から決まる点と違う点を持つ並びは測っていない。
    (point_of(curve, scalar)? == point).then_some(())?;
    key_of(kind, curve, point, scalar).map(Ok)
}

pub(crate) fn generate(kind: CurveUse, curve: Curve, entropy: &mut Entropy) -> Option<Key> {
    let scalar = over_curves!(curve, module => module::SecretKey::random(entropy).to_bytes().to_vec());
    let point = point_of(curve, &scalar)?;
    key_of(kind, curve, &point, &scalar)
}

/// 曲線の鍵 `point` で、座標の長さに揃えたハッシュ `prehash` の署名 `signature` (r と s) を確かめる。
pub(crate) fn verify(curve: Curve, point: &[u8], prehash: &[u8], signature: &[u8]) -> bool {
    over_curves!(curve, module => module::ecdsa::VerifyingKey::from_sec1_bytes(&sec1(point))
        .ok()
        .zip(module::ecdsa::Signature::from_slice(signature).ok())
        .is_some_and(|(key, signature)| key.verify_prehash(prehash, &signature).is_ok()))
}

/// 秘密の並び `secret` の鍵で `prehash` に署名する (r と s)。
pub(crate) fn sign(kind: CurveUse, curve: Curve, secret: &[u8], prehash: &[u8], entropy: &mut Entropy) -> Option<Vec<u8>> {
    let scalar = shaped(curve, kind.private_magic(curve), secret, 3)?.get(curve.size().saturating_mul(2)..)?;
    over_curves!(curve, module => {
        let key = module::ecdsa::SigningKey::from_slice(scalar).ok()?;
        let signature: module::ecdsa::Signature = key.sign_prehash_with_rng(entropy, prehash).ok()?;
        Some(signature.to_bytes().to_vec())
    })
}

/// 秘密の並び `secret` の鍵と、座標の並び `point` の相手の公開鍵で合意した値 (x 座標、ビッグエンディアン)。
pub(crate) fn agree(curve: Curve, secret: &[u8], point: &[u8]) -> Option<Vec<u8>> {
    let scalar = shaped(curve, CurveUse::Agreement.private_magic(curve), secret, 3)?.get(curve.size().saturating_mul(2)..)?;
    over_curves!(curve, module => {
        let own = module::SecretKey::from_slice(scalar).ok()?;
        let peer = module::PublicKey::from_sec1_bytes(&sec1(point)).ok()?;
        let shared = module::ecdh::diffie_hellman(own.to_nonzero_scalar(), peer.as_affine());
        Some(shared.raw_secret_bytes().to_vec())
    })
}

/// 曲線の位数の長さを超える分は捨て、足りなければ上を 0 で埋めたハッシュ。P-521 の 66 バイトを超えるハッシュは測っていないので `None`。
pub(crate) fn prehash(curve: Curve, hash: &[u8]) -> Option<Vec<u8>> {
    let size = curve.size();
    if hash.is_empty() || (curve == Curve::P521 && hash.len() > size) {
        return None;
    }
    let mut out = vec![0; size.saturating_sub(hash.len())];
    out.extend(hash.iter().take(size));
    Some(out)
}

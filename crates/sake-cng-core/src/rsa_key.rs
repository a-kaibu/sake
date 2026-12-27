//! RSA の鍵の並びと生成。秘密の指数は Windows と同じく (p-1)(q-1) を法にした e の逆元。

use num_bigint_dig::ModInverse;
use num_integer::Integer;
use num_traits::{CheckedMul, CheckedSub};
use rsa::traits::{PrivateKeyParts, PublicKeyParts};
use rsa::{BigUint, RsaPrivateKey, RsaPublicKey};

use crate::blob::{Imported, Key, PublicKey, RSA_FULL_MAGIC, RSA_HEADER, RSA_PRIVATE_MAGIC, RSA_PUBLIC_MAGIC, word};
use crate::entropy::Entropy;
use crate::{Algorithm, BAD_DATA};

/// RSA の法のビット数の上限 (BCRYPT の RSA の鍵の上限)。
pub(crate) const MODULUS_BITS: usize = 16_384;

/// 見出しの `at` バイト目の長さ。
fn length(blob: &[u8], at: usize) -> Option<usize> {
    usize::try_from(word(blob, at)?).ok()
}

/// 並びの見出しの後ろを、長さ `lengths` の数に分ける。残りも返す。
fn numbers<const N: usize>(blob: &[u8], lengths: [usize; N]) -> Option<([&[u8]; N], &[u8])> {
    let mut rest = blob.get(RSA_HEADER..)?;
    let mut parts = Vec::with_capacity(N);
    for length in lengths {
        let (head, tail) = rest.split_at_checked(length)?;
        parts.push(head);
        rest = tail;
    }
    Some((<[&[u8]; N]>::try_from(parts).ok()?, rest))
}

/// 公開鍵の並びの (指数, 法)。
pub(crate) fn public_parts(blob: &[u8]) -> Option<(&[u8], &[u8])> {
    let ([exponent, modulus], rest) = numbers(blob, [length(blob, 8)?, length(blob, 12)?])?;
    rest.is_empty().then_some((exponent, modulus))
}

/// (指数, 法) の公開鍵。
pub(crate) fn public_key(exponent: &[u8], modulus: &[u8]) -> Option<RsaPublicKey> {
    RsaPublicKey::new_with_max_size(BigUint::from_bytes_be(modulus), BigUint::from_bytes_be(exponent), MODULUS_BITS).ok()
}

pub(crate) fn import_public(blob: &[u8]) -> Option<Key> {
    let (exponent, modulus) = public_parts(blob).filter(|_| word(blob, 0) == Some(RSA_PUBLIC_MAGIC))?;
    public_key(exponent, modulus)?;
    Some(Key { public: PublicKey::new(Algorithm::Rsa, blob.to_vec()), secret: None })
}

/// `n`・`e`・素数から、秘密の指数を決めた鍵を組む。
fn assemble(modulus: BigUint, exponent: BigUint, first: BigUint, second: BigUint) -> Option<RsaPrivateKey> {
    let one = BigUint::from(1_u32);
    if first <= one || second <= one {
        return None;
    }
    let phi = first.checked_sub(&one)?.checked_mul(&second.checked_sub(&one)?)?;
    let private = (&exponent).mod_inverse(&phi)?.to_biguint()?;
    let key = RsaPrivateKey::from_components(modulus, exponent, private, vec![first, second]).ok()?;
    key.validate().ok()?;
    Some(key)
}

/// 秘密鍵の並び `secret` (RSA2 の形) の鍵。
pub(crate) fn private_key(secret: &[u8]) -> Option<RsaPrivateKey> {
    let lengths = [length(secret, 8)?, length(secret, 12)?, length(secret, 16)?, length(secret, 20)?];
    let ([exponent, modulus, first, second], _) = numbers(secret, lengths)?;
    assemble(BigUint::from_bytes_be(modulus), BigUint::from_bytes_be(exponent), BigUint::from_bytes_be(first), BigUint::from_bytes_be(second))
}

/// 見出し (印、ビット数、各長さ) と数を並べる。
fn blob_of(magic: u32, bits: u32, lengths: [usize; 4], parts: &[&[u8]]) -> Option<Vec<u8>> {
    let mut blob = [magic.to_le_bytes(), bits.to_le_bytes()].concat();
    for length in lengths {
        blob.extend_from_slice(&u32::try_from(length).ok()?.to_le_bytes());
    }
    for part in parts {
        blob.extend_from_slice(part);
    }
    Some(blob)
}

/// `value` を `width` バイトのビッグエンディアンにする。
pub(crate) fn wide(value: &BigUint, width: usize) -> Option<Vec<u8>> {
    let bytes = value.to_bytes_be();
    let mut out = vec![0; width.checked_sub(bytes.len())?];
    out.extend_from_slice(&bytes);
    Some(out)
}

/// 秘密鍵の並び `secret` (RSA2 の形) の、CRT の値まで持つ形 (RSA3)。
pub(crate) fn full_blob(secret: &[u8]) -> Option<Vec<u8>> {
    let key = private_key(secret)?;
    let [first, second] = key.primes() else { return None };
    let one = BigUint::from(1_u32);
    let lengths = [length(secret, 8)?, length(secret, 12)?, length(secret, 16)?, length(secret, 20)?];
    let [_, modulus_length, first_length, second_length] = lengths;
    let coefficient = second.mod_inverse(first)?.to_biguint()?;
    let mut blob = secret.to_vec();
    blob.splice(..4, RSA_FULL_MAGIC.to_le_bytes());
    blob.extend(wide(&key.d().mod_floor(&first.checked_sub(&one)?), first_length)?);
    blob.extend(wide(&key.d().mod_floor(&second.checked_sub(&one)?), second_length)?);
    blob.extend(wide(&coefficient, first_length)?);
    blob.extend(wide(key.d(), modulus_length)?);
    Some(blob)
}

/// RSA2 の形の秘密鍵の並びから鍵を作る。
fn key_of(secret: Vec<u8>) -> Option<Key> {
    private_key(&secret)?;
    let lengths = [length(&secret, 8)?, length(&secret, 12)?];
    let ([exponent, modulus], _) = numbers(&secret, lengths)?;
    let public = blob_of(RSA_PUBLIC_MAGIC, word(&secret, 4)?, [exponent.len(), modulus.len(), 0, 0], &[exponent, modulus])?;
    Some(Key { public: PublicKey::new(Algorithm::Rsa, public), secret: Some(secret) })
}

/// 秘密鍵の並びの、RSA2 の形の終わりの位置。
fn private_end(blob: &[u8]) -> Option<usize> {
    [8, 12, 16, 20].into_iter().try_fold(RSA_HEADER, |end, at| end.checked_add(length(blob, at)?))
}

pub(crate) fn import_private(blob: &[u8]) -> Imported {
    let kept = private_end(blob).filter(|_| word(blob, 0) == Some(RSA_PRIVATE_MAGIC)).and_then(|end| blob.get(..end));
    let Some(kept) = kept else { return Some(Err(BAD_DATA)) };
    key_of(kept.to_vec()).map(Ok)
}

pub(crate) fn import_full(blob: &[u8]) -> Imported {
    if word(blob, 0) != Some(RSA_FULL_MAGIC) {
        return Some(Err(BAD_DATA));
    }
    let mut secret = blob.get(..private_end(blob)?)?.to_vec();
    secret.splice(..4, RSA_PRIVATE_MAGIC.to_le_bytes());
    // CRT の値が素数から決まる値と違う並びと、後ろに余りのある並びは測っていない。
    (full_blob(&secret)?.as_slice() == blob).then_some(())?;
    key_of(secret).map(Ok)
}

/// `bits` ビットの鍵を作る。
pub(crate) fn generate(bits: usize, entropy: &mut Entropy) -> Option<Key> {
    let made = RsaPrivateKey::new(entropy, bits).ok()?;
    let [first, second] = made.primes() else { return None };
    let (exponent, modulus) = (made.e().to_bytes_be(), made.n().to_bytes_be());
    let (first, second) = (first.to_bytes_be(), second.to_bytes_be());
    let secret = blob_of(RSA_PRIVATE_MAGIC, u32::try_from(bits).ok()?, [exponent.len(), modulus.len(), first.len(), second.len()], &[&exponent, &modulus, &first, &second])?;
    key_of(secret)
}

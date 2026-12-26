//! Microsoft が署名用に信頼するルート証明書の、持ち主の名前と公開鍵。出どころと取った日は docs/measured/wintrust.md。

use crate::authenticode::Key;
use crate::der::{Reader, SEQUENCE};
use crate::signed::Certificate;

#[cfg(test)]
mod tests;

/// 一件は、名前の長さ (2 バイト)、名前の DER、鍵の種類 (0 は RSA、1 は P-256、2 は P-384)、鍵の長さ (2 バイト)、鍵。
const LIST: &[u8] = include_bytes!("roots.bin");

/// ルート証明書一つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Root<'a> {
    subject: &'a [u8],
    key: Key<'a>,
}

/// 長さの付いた欄と、その後。
fn field(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (&length, after) = bytes.split_first_chunk::<2>()?;
    after.split_at_checked(usize::from(u16::from_le_bytes(length)))
}

/// 頭の一件と、その後。
fn read(bytes: &[u8]) -> Option<(Root<'_>, &[u8])> {
    let (subject, after) = field(bytes)?;
    let (&kind, after) = after.split_first()?;
    let (bytes, after) = field(after)?;
    let key = match kind {
        0 => Key::Rsa(bytes),
        1 => Key::P256(bytes),
        2 => Key::P384(bytes),
        _ => return None,
    };
    Some((Root { subject, key }, after))
}

/// 一覧の全て。
fn all() -> impl Iterator<Item = Root<'static>> {
    let mut rest = LIST;
    std::iter::from_fn(move || {
        let (root, after) = read(rest)?;
        rest = after;
        Some(root)
    })
}

/// 署名者の証明書からの鎖 `chain` の末が、一覧のルートか、一覧のルートが署名した証明書か。確かめられない方式なら `None`。
#[must_use]
pub fn anchored(chain: &[Certificate<'_>]) -> Option<bool> {
    anchored_in(chain, all())
}

/// [`anchored`] を一覧 `roots` で答える。
fn anchored_in<'a>(chain: &[Certificate<'_>], roots: impl Iterator<Item = Root<'a>>) -> Option<bool> {
    let top = chain.last()?;
    Reader::new(top.subject).expect(SEQUENCE)?;
    let mut unread = false;
    for root in roots {
        if root.subject == top.subject && Key::of(top) == Some(root.key) {
            return Some(true);
        }
        if root.subject == top.issuer {
            match root.key.signed(top) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => unread = true,
            }
        }
    }
    (!unread).then_some(false)
}

//! 流れから読んだ、または読むことになる塊の中身の並び。メタデータの読み手はここから作る。

use sake_save::Save;

use super::super::Inside;
use super::Extent;

/// 流れから読んだ一つの塊の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Listed {
    /// 図形の制御の中身。
    Control([u8; 4]),
    /// 注釈か応用の拡張の、区切りから終わりの 0 まで。
    Extension {
        /// 拡張の種類。
        label: u8,
        /// 塊の全て。
        raw: Vec<u8>,
    },
    /// 区切りを除いた絵の記述子。
    Shot([u8; 9]),
    /// OnDemand でまだ読んでいない塊。初めて中身を尋ねたときに `parts` を流れから読む。
    Pending {
        /// 拡張の種類。絵の記述子は [`super::super::IMAGE`]。
        label: u8,
        /// 塊の区切りの位置。
        at: u64,
        /// 読むもの。
        parts: Vec<Extent>,
    },
    /// 中身を読み切れていないか、一部しか読まない塊 (文字の拡張)。
    Unread,
}

/// 塊 `inside` で読んだバイト `raw` を一つの区画にする。`parts` は読むことにしたもの。
///
/// # 契約
/// - 後: 読むことにした長さに足りなければ `Unread` @test(sake_windowscodecs_core::incoming::gif::loading::tests::read_blocks_are_listed)
pub(super) fn listed(inside: Inside, label: u8, parts: &[Extent], raw: Vec<u8>) -> Listed {
    let wanted = parts.iter().try_fold(0_usize, |sum, part| sum.checked_add(usize::try_from(part.len).ok()?));
    if wanted != Some(raw.len()) {
        return Listed::Unread;
    }
    match inside {
        Inside::Control => match <[u8; 4]>::try_from(raw) {
            Ok(body) => Listed::Control(body),
            Err(_) => Listed::Unread,
        },
        Inside::Image => match <[u8; 9]>::try_from(raw) {
            Ok(head) => Listed::Shot(head),
            Err(_) => Listed::Unread,
        },
        Inside::Skip { .. } => Listed::Extension { label, raw },
        Inside::Text { .. } => Listed::Unread,
    }
}

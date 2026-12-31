//! 小塊を一つずつたどらない形: XMP を持つアプリの拡張と、流れの終わり。

use super::super::stage::Want;
use super::super::{Step, Walk, STREAM_READ};
use super::parts::extent;

/// XMP を持つアプリの拡張の名前。中身は小塊ではなく、まとめて読む。
const XMP: &[u8] = b"XMP DataXMP";
/// XMP の中身の始まりの、塊の始まりからの位置。
const XMP_DATA: u64 = 14;
/// 中身を読む形を測っていないアプリの名前の始まり。
pub(in crate::incoming::gif) const UNMEASURED_APPLICATION: &[u8] = b"XMP Data";

impl Walk {
    /// アプリの拡張の名前 `name` を読んだ。XMP は名前の後から終わりの 0 の前までを一度に読む。
    ///
    /// # 契約
    /// - 拒む: 測っていない XMP の名前は偽
    /// - 後: XMP なら残りの読みを入れ替える @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub(super) fn named(&mut self, name: &[u8]) -> bool {
        if name != XMP {
            return !name.starts_with(UNMEASURED_APPLICATION);
        }
        let Some(loading) = self.loading.as_mut() else { return false };
        let Some(end) = loading.subs.last() else { return false };
        let Ok(len) = u32::try_from(end.at.saturating_sub(XMP_DATA)) else { return false };
        let end = end.at;
        loading.parts.truncate(2);
        loading.parts.push(extent(XMP_DATA, len));
        loading.parts.push(extent(end, 1));
        true
    }
    /// 流れの終わりで、要る `want` のバイトが足りなかった。
    ///
    /// # 契約
    /// - 拒む: 塊の区切りと小塊の長さのほかが足りない形は `None`
    /// - 後: OnLoad で絵があれば作り終え、絵の後をたどる途中は `Cut`、最初の絵の前の小塊は WINCODEC_ERR_STREAMREAD @test(sake_windowscodecs_core::incoming::gif::loading::tests::cut_streams_answer_as_windows)
    pub(in crate::incoming::gif) fn ran_out(&mut self, want: Want) -> Option<Step> {
        let kept = self.loading.as_ref().is_some_and(|loading| loading.creating && !loading.frames.is_empty());
        if kept {
            return Some(self.finish(false));
        }
        match want {
            Want::Introducer | Want::Length { .. } if self.skipping => Some(Step::Cut),
            Want::Length { .. } => Some(Step::Failed(STREAM_READ)),
            Want::Introducer | Want::Label | Want::Name { .. } | Want::Terminator | Want::Descriptor | Want::CodeSize => None,
        }
    }
}

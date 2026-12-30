//! 絵が画素を分け合い、手放す。

use sake_core::end::Broken;
use sake_ordered::BTreeSet;
use sake_winapi::step::Ask;

use crate::image::sheets::{Sheets, Source};

/// 無くなった画素の後始末の頼み: GDI+ の確保した画素のブロックを返し、絵が持つ流れの参照と開いたファイルを放す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Discard {
    /// 返すブロック。
    pub block: Option<u32>,
    /// ファイルか流れから読んだ絵の値。
    pub source: Option<Source>,
}

impl Ask for Discard {
    type Reply = ();
}

/// 画素の表と絵の表が食い違うときの失敗。
pub(crate) const fn lost() -> Broken {
    Broken::State("絵の画素が表に無い")
}

/// 番号 `key` の画素を分け合う絵を一つ増やす。
///
/// # 契約
/// - 拒む: 表に無いか、数が尽きれば内部の不変条件の違反
/// - 後: 数が一つ増える @test(sake_gdiplus_core::image::calls::tests::an_image_is_made_shared_and_left)
pub fn share(sheets: &mut Sheets, key: u32) -> Result<(), Broken> {
    let Some(sheet) = sheets.held.get_mut(&key) else { return Err(lost()) };
    let Some(users) = sheet.users.checked_add(1) else { return Err(lost()) };
    sheet.users = users;
    Ok(())
}

/// 番号 `key` の画素を分け合う絵を一つ減らす。
///
/// # 契約
/// - 拒む: 表に無ければ内部の不変条件の違反
/// - 後: 絵が残れば `None`。無くなれば表から消し、返すものの頼み。色の並びを替えて貸し出したままのブロックは、GDI+ が終わるまで残る @test(sake_gdiplus_core::image::calls::tests::an_image_is_made_shared_and_left)
pub fn leave(sheets: &mut Sheets, pixels: &mut BTreeSet<u32>, key: u32) -> Result<Option<Discard>, Broken> {
    let Some(sheet) = sheets.held.get_mut(&key) else { return Err(lost()) };
    if let Some(users) = sheet.users.checked_sub(1).filter(|users| *users != 0) {
        sheet.users = users;
        return Ok(None);
    }
    let block = if sheet.owned { Some(sheet.plane.scan0) } else { None };
    let source = sheets.held.remove(&key).and_then(|sheet| sheet.source);
    if let Some(block) = block {
        pixels.remove(&block);
    }
    Ok((block.is_some() || source.is_some()).then_some(Discard { block, source }))
}

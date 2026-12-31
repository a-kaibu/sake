//! スレッドごとの変数の始まりの値。

use super::{Section, Template, Unlinkable};

/// スレッドごとの変数の始まりの値のセクション (`S_THREAD_LOCAL_REGULAR`・`S_THREAD_LOCAL_ZEROFILL`)。
const TEMPLATE_SECTIONS: [u8; 2] = [0x11, 0x12];

/// `sections` の、スレッドごとの変数の始まりの値。無ければ `None`。
///
/// # 契約
/// - 拒む: 番地の終わりが 64 ビットを越えるか、揃えが 2 の冪で書けなければ `Commands` @test(sake-macho linking::tests::the_template_covers_the_thread_sections)
/// - 後: 一番前のセクションから一番後ろの終わりまでで、揃えは一番大きいもの @test(sake-macho linking::tests::the_template_covers_the_thread_sections)
pub(super) fn template(sections: &[Section]) -> Result<Option<Template>, Unlinkable> {
    let mut found: Option<(u64, u64, u32)> = None;
    for section in sections.iter().filter(|section| TEMPLATE_SECTIONS.contains(&section.kind)) {
        let end = section.address.checked_add(section.size).ok_or(Unlinkable::Commands)?;
        found = Some(match found {
            None => (section.address, end, section.align),
            Some((start, last, align)) => (start.min(section.address), last.max(end), align.max(section.align)),
        });
    }
    let Some((start, end, align)) = found else { return Ok(None) };
    let align = 1_u64.checked_shl(align).ok_or(Unlinkable::Commands)?;
    Ok(Some(Template { start, len: end.saturating_sub(start), align }))
}

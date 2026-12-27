//! PT_LOAD の区画を読む。

use kome::{Access, Prot};
use sake_mem::guest::len64;
use sake_process::space::{page_down, page_up};

use super::{ElfError, Feature, Malformed, PF_R, PF_W, PF_X, ProgramHeader, Segment};

/// 区画の旗の権限。
///
/// # 契約
/// - 後: 読み・書き・実行の旗の権限。どちらの CPU のページも、書けるか実行できれば読める @test(sake-linux elf::tests::protections_follow_the_flags)
pub(super) const fn protection(flags: u32) -> Prot {
    let (read, write, execute) = (flags & PF_R != 0, flags & PF_W != 0, flags & PF_X != 0);
    Prot::NONE.with_if(Access::Read, read || write || execute).with_if(Access::Write, write).with_if(Access::Execute, execute)
}

/// 区画 `header` を、ファイル `exe` から作る。`limit` は番地の上限 (含まない)。
///
/// # 契約
/// - 拒む: ファイルの部分がメモリの部分より長い、番地と位置のページの中の位置が違う、番地の上限を超えるなら `Malformed::Segment`。ファイルの終わりより後のページを見せるなら `Feature::PastEndOfFile`
/// - 後: ファイルのページをそのまま写した内容と、その後の 0 のページ @test(sake-linux elf::tests::a_segment_shows_whole_file_pages) @test(sake-linux elf::tests::the_rest_of_the_last_page_is_zero_only_past_the_file_part)
pub(super) fn segment(exe: &[u8], header: ProgramHeader, limit: u64) -> Result<Segment, ElfError> {
    let ProgramHeader { offset, address, file_len, memory_len, .. } = header;
    let start = page_down(address);
    let lead = address.wrapping_sub(start);
    // 番地の上限はページの境なので、切り上げる前に比べても同じ。
    let end = address.checked_add(memory_len).filter(|end| *end <= limit).ok_or(Malformed::Segment)?;
    let memory_end = page_up(end);
    if file_len > memory_len || (file_len > 0 && offset.wrapping_sub(page_down(offset)) != lead) {
        return Err(Malformed::Segment.into());
    }
    let prot = protection(header.flags);
    if file_len == 0 {
        return Ok(Segment { start, contents: Vec::new(), zeroes: memory_end.saturating_sub(start), prot, offset: 0 });
    }
    // ファイルの部分の、内容の中での終わり。
    let part_end = lead.saturating_add(file_len);
    let shown = page_up(part_end);
    let file_start = page_down(offset);
    if file_start.saturating_add(page_down(shown.wrapping_sub(1))) >= len64(exe.len()) {
        return Err(ElfError::Unsupported(Feature::PastEndOfFile));
    }
    let size = |value: u64| usize::try_from(value).map_err(|_| ElfError::Malformed(Malformed::Segment));
    let shown_len = size(shown)?;
    let mut contents: Vec<u8> = exe.iter().copied().skip(size(file_start)?).take(shown_len).collect();
    contents.resize(shown_len, 0);
    if memory_len > file_len
        && let Some(rest) = contents.get_mut(size(part_end)?..)
    {
        rest.fill(0);
    }
    Ok(Segment { start, contents, zeroes: memory_end.saturating_sub(start.saturating_add(shown)), prot, offset: file_start })
}

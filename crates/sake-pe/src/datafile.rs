//! データとして読み込んだ PE の資源。置かずにファイルの並びのまま読むので、資源の在りかはファイルの中の位置になる
//! (Windows 実機 guest/datafile.golden の offset)。

use super::*;

/// ファイル `file` の資源の表。在りかはファイルの中の位置。資源のディレクトリが無ければ `None`。
///
/// # 契約
/// - 拒む: [`parse`]・[`parse_dll`] の拒むものと、資源の在りかがどのセクションのファイルの中身にも無いファイル
/// - 後: 置いたイメージと同じ資源の、ファイルの中の位置の表 @test(sake::guests datafile::the_default_host_matches_windows) @test(sake::guests x64datafile::the_default_host_matches_windows)
pub fn datafile_resources(file: &[u8]) -> Result<Option<Resources>, PeError> {
    let short = PeError::Truncated(Part::CoffHeader);
    let coff = host_len(u32_at(file, 0x3C).ok_or(short)?).checked_add(4).ok_or(short)?;
    let field = |offset: usize| coff.checked_add(offset).and_then(|at| u16_at(file, at)).ok_or(short);
    let machine = field(0)?;
    let dll = field(18)? & 0x2000 != 0;
    let resources = match (machine == <u64 as Width>::MACHINE, dll) {
        (true, true) => parse_dll::<u64>(file)?.resources,
        (true, false) => parse::<u64>(file)?.resources,
        (false, true) => parse_dll::<u32>(file)?.resources,
        (false, false) => parse::<u32>(file)?.resources,
    };
    let Some(resources) = resources else { return Ok(None) };
    let sections = coff.checked_add(20).and_then(|at| at.checked_add(usize::from(field(16).ok()?))).ok_or(short)?;
    let count = usize::from(field(2)?);
    let offset = |rva: u32| -> Option<u32> {
        (0..count).find_map(|index| {
            let at = index.checked_mul(40)?.checked_add(sections)?;
            let value = |offset: usize| u32_at(file, at.checked_add(offset)?);
            let (start, len, raw) = (value(12)?, value(16)?, value(20)?);
            let within = rva.checked_sub(start)?;
            (within < len).then(|| raw.checked_add(within))?
        })
    };
    resources.moved(offset).map(Some).ok_or(PeError::Malformed(Defect::Resource))
}

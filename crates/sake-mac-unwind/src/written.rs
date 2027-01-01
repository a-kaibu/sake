//! 試験の `__eh_frame` を別の実装で書く。

use gimli::LittleEndian;
use gimli::write::{CommonInformationEntry, EhFrame, EndianVec, FrameDescriptionEntry, FrameTable};

/// CIE 一つと FDE 一つの節。
pub(crate) fn section(common: CommonInformationEntry, entry: FrameDescriptionEntry) -> Vec<u8> {
    let mut table = FrameTable::default();
    let common = table.add_cie(common);
    table.add_fde(common, entry);
    let mut section = EhFrame::from(EndianVec::new(LittleEndian));
    table.write_eh_frame(&mut section).unwrap();
    let mut data = section.0.into_vec();
    data.extend_from_slice(&[0; 4]);
    data
}

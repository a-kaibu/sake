//! 置いた像の Mach-O の頭から、巻き戻しの表の節を見つける。

/// 節の番地 (ずらす前) と大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// 番地。
    pub address: u64,
    /// 大きさ。
    pub size: u64,
}

/// 像の巻き戻しの表の節。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sections {
    /// `__TEXT,__unwind_info`。
    pub unwind_info: Option<Place>,
    /// `__TEXT,__eh_frame`。
    pub eh_frame: Option<Place>,
}

/// `mach_header_64` の大きさ。
pub const HEADER: usize = 32;
/// `LC_SEGMENT_64`。
const SEGMENT: u32 = 0x19;
/// `segment_command_64` と `section_64` の大きさ。
const COMMAND: usize = 72;
const SECTION: usize = 80;

fn word(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..)?.first_chunk().map(|bytes| u32::from_le_bytes(*bytes))
}

fn long(data: &[u8], at: usize) -> Option<u64> {
    data.get(at..)?.first_chunk().map(|bytes| u64::from_le_bytes(*bytes))
}

/// 16 バイトの名前が `name` か。
fn named(data: &[u8], at: usize, name: &[u8]) -> bool {
    let Some(field) = data.get(at..).and_then(<[u8]>::first_chunk::<16>) else { return false };
    field.starts_with(name) && field.get(name.len()).is_none_or(|byte| *byte == 0)
}

/// 頭 (`mach_header_64`) の述べる、頭と読み込みの命令の大きさ。
///
/// # 契約
/// - 拒む: 頭が短ければ `None`
/// - 後: 32 バイトの頭と命令の大きさの和 @test(the_sections_of_the_text_segment_are_found)
#[must_use]
pub fn described_size(header: &[u8]) -> Option<usize> {
    usize::try_from(word(header, 20)?).ok().map(|commands| commands.saturating_add(HEADER))
}

/// 節の並び。
#[derive(Clone, Copy)]
struct Listed {
    first: usize,
    count: u32,
}

/// `__TEXT` の節の並び (無ければ空)。命令か節が `image` の外に出れば `None`。
fn text(image: &[u8]) -> Option<Listed> {
    let commands = word(image, 16)?;
    let mut at = HEADER;
    let mut number = 0;
    while number < commands {
        let kind = word(image, at)?;
        let size = word(image, at.saturating_add(4))?;
        if size == 0 {
            return None;
        }
        if kind == SEGMENT && named(image, at.saturating_add(8), b"__TEXT") {
            return listed(image, at);
        }
        at = at.saturating_add(usize::try_from(size).ok()?);
        number = number.saturating_add(1);
    }
    Some(Listed { first: 0, count: 0 })
}

/// `at` のセグメントの命令の節の並び。
fn listed(image: &[u8], at: usize) -> Option<Listed> {
    let count = word(image, at.saturating_add(64))?;
    let first = at.saturating_add(COMMAND);
    let length = usize::try_from(count).ok()?.saturating_mul(SECTION);
    if first.saturating_add(length) > image.len() {
        return None;
    }
    Some(Listed { first, count })
}

/// 名前が `name` の節の置き場。
fn section(image: &[u8], listed: Listed, name: &[u8]) -> Option<Place> {
    let mut at = listed.first;
    let mut number = 0;
    while number < listed.count {
        if named(image, at, name) {
            let address = long(image, at.saturating_add(32))?;
            let size = long(image, at.saturating_add(40))?;
            return Some(Place { address, size });
        }
        at = at.saturating_add(SECTION);
        number = number.saturating_add(1);
    }
    None
}

/// 頭と読み込みの命令 `image` の、`__TEXT` の巻き戻しの表の節。
///
/// # 契約
/// - 拒む: 命令か節が `image` の外に出るか、命令の大きさが 0 なら `None`
/// - 後: 名前の合う節の番地と大きさ @test(the_sections_of_the_text_segment_are_found)
#[must_use]
pub fn sections(image: &[u8]) -> Option<Sections> {
    let listed = text(image)?;
    let unwind_info = section(image, listed, b"__unwind_info");
    let eh_frame = section(image, listed, b"__eh_frame");
    Some(Sections { unwind_info, eh_frame })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn name(text: &[u8]) -> [u8; 16] {
        std::array::from_fn(|at| text.get(at).copied().unwrap_or(0))
    }

    /// `__TEXT` に `names` の節を持つ頭。
    fn built(names: &[(&str, u64, u64)]) -> Vec<u8> {
        let small = |value: usize| u32::try_from(value).unwrap().to_le_bytes();
        let segment = COMMAND.saturating_add(names.len().saturating_mul(SECTION));
        let mut data = vec![0; HEADER];
        data[16..20].copy_from_slice(&small(2));
        data[20..24].copy_from_slice(&small(segment.saturating_add(16)));
        // (ほかの種類の命令を一つ先に置く)
        data.extend_from_slice(&0x1Bu32.to_le_bytes());
        data.extend_from_slice(&small(16));
        data.extend_from_slice(&[0; 8]);
        let mut command = vec![0; COMMAND];
        command[..4].copy_from_slice(&SEGMENT.to_le_bytes());
        command[4..8].copy_from_slice(&small(segment));
        command[8..24].copy_from_slice(&name(b"__TEXT"));
        command[64..68].copy_from_slice(&small(names.len()));
        data.extend(command);
        for (section, address, size) in names {
            let mut entry = vec![0; SECTION];
            entry[..16].copy_from_slice(&name(section.as_bytes()));
            entry[32..40].copy_from_slice(&address.to_le_bytes());
            entry[40..48].copy_from_slice(&size.to_le_bytes());
            data.extend(entry);
        }
        data
    }

    proptest! {
        #[test]
        fn the_sections_of_the_text_segment_are_found(info: Option<(u64, u64)>, frame: Option<(u64, u64)>, other: u64) {
            let mut names = vec![("__text", other, other), ("__unwind_infos", other, other)];
            names.extend(info.map(|(address, size)| ("__unwind_info", address, size)));
            names.extend(frame.map(|(address, size)| ("__eh_frame", address, size)));
            let data = built(&names);
            prop_assert_eq!(described_size(&data), Some(data.len()));
            let place = |found: Option<(u64, u64)>| found.map(|(address, size)| Place { address, size });
            prop_assert_eq!(sections(&data), Some(Sections { unwind_info: place(info), eh_frame: place(frame) }));
        }

        #[test]
        fn a_damaged_header_does_not_panic(data in prop::collection::vec(any::<u8>(), 0..200)) {
            prop_assert!(sections(&data).is_none_or(|found| found == found));
            prop_assert!(described_size(&data).is_none_or(|size| size >= HEADER));
        }
    }
}

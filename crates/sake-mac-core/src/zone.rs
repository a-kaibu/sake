//! CoreFoundation の時間帯の名前 (`CFTimeZoneCopySystem` と `CFString`、macOS 26 Intel、kikizake の
//! mac/objc/zone-string.m)。このホストの時間帯は協定世界時で、名前は `GMT`。

/// 時間帯の名前。
pub const NAME: &[u8] = b"GMT";
/// `kCFStringEncodingUTF8`。
pub const UTF8: u32 = 0x0800_0100;
/// 時間帯の番地。指す先の無い番地で、`CF` の関数にだけ渡る。
pub const ZONE: u64 = 0xA000_0000_0000_0010;
/// 名前の文字列の番地。
pub const STRING: u64 = 0xA000_0000_0000_0020;

/// 名前の一部。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 始まりの文字。
    pub location: u64,
    /// 文字の数。
    pub length: u64,
}

/// 名前の `part` を UTF-8 にしたバイト。入れ物の大きさ `capacity` が無ければ全部、あれば入る分。名前の外を指す
/// 部分は `None`。
///
/// # 契約
/// - 後: 部分の先頭から入れ物に入る分 @test(the_bytes_are_the_part_that_fits)
#[must_use]
pub fn copied(part: Part, capacity: Option<u64>) -> Option<&'static [u8]> {
    let start = usize::try_from(part.location).ok()?;
    let end = usize::try_from(part.location.checked_add(part.length)?).ok()?;
    let whole = NAME.get(start..end)?;
    let room = match capacity {
        Some(capacity) => usize::try_from(capacity).ok()?.min(whole.len()),
        None => whole.len(),
    };
    whole.get(..room)
}

#[cfg(test)]
mod tests;

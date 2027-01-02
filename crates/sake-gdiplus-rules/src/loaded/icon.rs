//! GDI+ の ICO の読み方 (guest/gdipicon.golden)。目録の最後の絵だけを読む。画素は WIC と同じ。

use super::Refusal;

#[cfg(test)]
mod tests;

/// 目録の一つの長さ。
const ENTRY: usize = 16;

/// 目録の一つ `entry` の指す DIB だけを持つ ICO。PNG の絵と、ファイルに収まらない絵は `Unmeasured`。
fn alone(data: &[u8], entry: &[u8; ENTRY]) -> Result<Vec<u8>, Refusal> {
    let (head, place) = entry.split_at(8);
    let &[length, start] = place.as_chunks::<4>().0 else { return Err(Refusal::Unmeasured) };
    let (size, start) = (length, usize::try_from(u32::from_le_bytes(start)).map_err(|_| Refusal::Unmeasured)?);
    let length = usize::try_from(u32::from_le_bytes(size)).map_err(|_| Refusal::Unmeasured)?;
    let body = data.get(start..).and_then(|rest| rest.get(..length)).ok_or(Refusal::Unmeasured)?;
    if super::png_signature(body) {
        return Err(Refusal::Unmeasured);
    }
    let mut made = vec![0, 0, 1, 0, 1, 0];
    made.extend_from_slice(head);
    made.extend(size);
    made.extend([22, 0, 0, 0]);
    made.extend_from_slice(body);
    Ok(made)
}

/// `data` の目録の絵を一つずつ持つ ICO の並び。ICO でなければ `None`。目録がファイルに収まらないか絵が無ければ `Unmeasured`。
///
/// # 契約
/// - 拒む: PNG の絵を持つ目録は `Unmeasured` @test(sake_gdiplus_rules::loaded::icon::tests::each_entry_stands_alone)
/// - 後: 目録の順の、絵が一つの ICO @test(sake_gdiplus_rules::loaded::icon::tests::each_entry_stands_alone)
pub fn entries(data: &[u8]) -> Option<Result<Vec<Vec<u8>>, Refusal>> {
    let [0, 0, 1, 0, low, high] = *data.first_chunk::<6>()? else { return None };
    let count = usize::from(u16::from_le_bytes([low, high]));
    let directory = data.get(6..).and_then(|rest| rest.get(..count.checked_mul(ENTRY)?)).filter(|_| count > 0);
    Some(match directory {
        Some(directory) => directory.as_chunks::<ENTRY>().0.iter().map(|entry| alone(data, entry)).collect(),
        None => Err(Refusal::Unmeasured),
    })
}

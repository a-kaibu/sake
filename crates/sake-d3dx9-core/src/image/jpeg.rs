//! JPEG。印を順に読み、走査の見出し (SOS) まで見る。
//!
//! 一回の走査で全部の成分を持つ順の JPEG は、走査の見出しの終わりの 3 バイト手前まであれば読める (libjpeg が残りを長さを越えて読む)。
//! それより短くすると d3dx は失敗するか返ってこない。段階的な JPEG と走査を分けた JPEG は終わりの印まで要る。

use super::{FileFormat, Info, array, format};

/// 走査の見出しから終わりの印を探す。
fn ends(data: &[u8], from: usize) -> Option<()> {
    data.get(from..)?.windows(2).any(|pair| pair == [0xFF, 0xD9]).then_some(())
}

/// JPEG。
///
/// # 契約
/// - 拒む: 8 ビットでない、成分が 1 つでも 3 つでもない、扱わないフレームの種類、SOS までが欠けていれば `None`
/// - 後: 灰色は L8、3 成分は X8R8G8B8 @test(sake::guests d3dximage::the_default_host_matches_windows)
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
pub(super) fn read(data: &[u8]) -> Option<Info> {
    let mut at = 2usize;
    let mut frame = None;
    loop {
        let [lead, marker] = array(data, at)?;
        if lead != 0xFF {
            return None;
        }
        // 印の前の 0xFF の詰め物。
        if marker == 0xFF {
            at = at.checked_add(1)?;
            continue;
        }
        let body = at.checked_add(2)?;
        let length = usize::from(u16::from_be_bytes(array(data, body)?));
        match marker {
            0xC0..=0xC2 => {
                let [precision, h0, h1, w0, w1, components] = array(data, body.checked_add(2)?)?;
                let (width, height) = (u16::from_be_bytes([w0, w1]), u16::from_be_bytes([h0, h1]));
                let found = match components {
                    1 => format::L8,
                    3 => format::X8R8G8B8,
                    _ => return None,
                };
                if precision != 8 || width == 0 || height == 0 {
                    return None;
                }
                frame = Some((Info::flat(u32::from(width), u32::from(height), found, FileFormat::Jpg), components, marker == 0xC2));
            }
            // 他のフレームの種類 (DHT の 0xC4 と 0xC8・0xCC を除く)。
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xD9 => return None,
            0xDA => {
                let (found, components, progressive) = frame?;
                let [scanned] = array(data, body.checked_add(2)?)?;
                if progressive || scanned < components {
                    ends(data, body)?;
                } else if data.len().checked_add(3)? < body.checked_add(length)? {
                    return None;
                }
                return Some(found);
            }
            _ => {}
        }
        at = body.checked_add(length)?;
    }
}

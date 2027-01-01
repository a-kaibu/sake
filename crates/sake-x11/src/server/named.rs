//! 色の名前を聞く要求 (`AllocNamedColor` と `LookupColor`)。名前の表は X.Org の `rgb.txt`。

use super::colormap::channels;
use super::{Client, Code, Fail, Server};
use crate::wire::Fields;

const TABLE: &str = include_str!("rgb.txt");

/// 表の名前の色の画素。大文字と小文字は区別しない。
pub(super) fn pixel(name: &[u8]) -> Option<u32> {
    for line in TABLE.lines() {
        let mut parts = line.splitn(4, ' ');
        let (Some(red), Some(green), Some(blue), Some(known)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        if !known.as_bytes().eq_ignore_ascii_case(name) {
            continue;
        }
        if let (Ok(red), Ok(green), Ok(blue)) = (red.parse(), green.parse(), blue.parse()) {
            return Some(u32::from_le_bytes([blue, green, red, 0]));
        }
    }
    None
}

/// 長さ、2 バイトの空き、名前の順の欄を最後まで読む。
pub(super) fn counted<'a>(fields: &mut Fields<'a>) -> Result<&'a [u8], Fail> {
    let length = usize::from(fields.u16()?);
    fields.skip(2)?;
    let name = fields.bytes(length)?;
    fields.end()?;
    Ok(name)
}

impl Server {
    /// 色の表の番号と名前を読んで、名前の色の画素を返す。無い名前は `Name` の誤り。
    fn named(&self, fields: &mut Fields<'_>) -> Result<(u32, u32), Fail> {
        let colormap = fields.u32()?;
        let name = counted(fields)?;
        self.colormap(colormap)?;
        pixel(name).map(|found| (colormap, found)).ok_or(Fail::Error(Code::Name, 0))
    }

    /// 返事は、画素、表の色、画面の色。TrueColor の 8 ビットなので二つの色は同じ。
    pub(super) fn alloc_named_color(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let (colormap, pixel) = self.named(fields)?;
        self.colormaps.cells.take(colormap, client, pixel);
        let [red, green, blue] = channels(pixel);
        self.reply(client, 0, |out| out.u32(pixel).u16(red).u16(green).u16(blue).u16(red).u16(green).u16(blue).zeros(8));
        Ok(())
    }

    pub(super) fn lookup_color(&mut self, client: Client, fields: &mut Fields<'_>) -> Result<(), Fail> {
        let [red, green, blue] = channels(self.named(fields)?.1);
        self.reply(client, 0, |out| out.u16(red).u16(green).u16(blue).u16(red).u16(green).u16(blue).zeros(12));
        Ok(())
    }
}

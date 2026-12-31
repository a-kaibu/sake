//! 要素の呼び出し (glArrayElement)。

use super::*;

impl Arrays {
    /// 要素 `element` の呼び出しを、`read` で読んだ値から作って `made` の後に足す (glArrayElement)。
    ///
    /// # 契約
    /// - 拒む: `read` の拒む番地では、その答え
    /// - 後: 使う配列の要素を [`ORDER`] の順に読んだ呼び出し @test(elements_become_their_calls)
    /// - 失敗: 変えうる made — 読めない配列より前の呼び出しが残る @test(elements_become_their_calls)
    #[flux_rs::spec(fn<E, R>(&Self, u32, &mut R, &mut Vec<Command>) -> Result<(), E>)]
    pub fn element<E, R: FnMut(Source, &mut [u8]) -> Result<(), E>>(&self, element: u32, read: &mut R, made: &mut Vec<Command>) -> Result<(), E> {
        for array in ORDER {
            if array == Array::Vertex {
                for index in 1..MOST_ATTRIBUTES {
                    made.extend(self.attribute_element(index, element, read)?);
                }
                // 番号 0 の属性の配列は、位置の配列の代わりに頂点を渡す。
                if let Some(position) = self.attribute_element(0, element, read)? {
                    made.push(position);
                    continue;
                }
            }
            // テクスチャの座標は、向いている単位によらず全ての単位を読む。
            let tracks: [Option<(&Track, u32)>; UNITS] = match array {
                Array::Coord => core::array::from_fn(|unit| self.coords.get(unit).zip(u32::try_from(unit).ok())),
                Array::Vertex | Array::Normal | Array::Color | Array::Index | Array::Edge => core::array::from_fn(|unit| (unit == 0).then(|| (self.get(array), 0))),
            };
            for (track, unit) in tracks.into_iter().flatten() {
                if !track.enabled {
                    continue;
                }
                let mut bytes = [0; 32];
                let (part, _) = bytes.split_at_mut_checked(crate::number::index(track.len())).absent_default(Absent::OutOfRange);
                read(Source { buffer: track.buffer, at: track.place(element) }, part)?;
                let command = array.command(track.kind, part);
                made.push(if let Command::TexCoord(coords) = command && unit != 0 { Command::MultiTexCoord(TEXTURE0.saturating_add(unit), coords) } else { command });
            }
        }
        Ok(())
    }
}

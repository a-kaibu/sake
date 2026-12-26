//! バイト列を頭から読む位置。NE の表はどれも、決まった大きさの欄と長さ付きの文字列が順に並ぶ。

/// バイト列の、まだ読んでいない残り。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    /// `data` の `at` バイト目から読む。
    ///
    /// # 契約
    /// - 拒む: `at` が `data` の外なら `None`
    /// - 後: `at` から終わりまでを残りに持つ @test(fields_are_little_endian_and_in_order)
    ///
    /// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す)
    pub(crate) fn at(data: &'a [u8], at: usize) -> Option<Cursor<'a>> {
        Some(Cursor { rest: data.get(at..)? })
    }

    /// 次の `len` バイト。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ `None` で、動かない
    /// - 後: 続きの `len` バイトで、位置が `len` バイト進む @test(fields_are_little_endian_and_in_order)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 長さはどの値でも (届かなければ None で返す)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<&[u8]>)]
    pub(crate) fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.rest.split_at_checked(len)?;
        self.rest = rest;
        Some(head)
    }

    /// 次の 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None` で、動かない
    /// - 後: 続きの 1 バイトで、位置が 1 バイト進む @test(fields_are_little_endian_and_in_order)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 値はファイルのバイトのまま (どの値でもありうる)
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    pub(crate) fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(*byte)
    }

    /// 次の 16 ビット (リトルエンディアン)。
    ///
    /// # 契約
    /// - 拒む: 残りが 2 バイトに足りなければ `None` で、動かない
    /// - 後: 続きの 2 バイトの数で、位置が 2 バイト進む @test(fields_are_little_endian_and_in_order) @kani(fields_never_pass_the_end)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 値はファイルのバイトのまま (どの値でもありうる)
    #[flux_rs::spec(fn(&mut Self) -> Option<u16>)]
    pub(crate) fn word(&mut self) -> Option<u16> {
        let (word, rest) = self.rest.split_first_chunk::<2>()?;
        self.rest = rest;
        Some(u16::from_le_bytes(*word))
    }

    /// 次の 32 ビット (リトルエンディアン)。
    ///
    /// # 契約
    /// - 拒む: 残りが 4 バイトに足りなければ `None` で、動かない
    /// - 後: 続きの 4 バイトの数で、位置が 4 バイト進む @test(fields_are_little_endian_and_in_order) @kani(fields_never_pass_the_end)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 値はファイルのバイトのまま (どの値でもありうる)
    #[flux_rs::spec(fn(&mut Self) -> Option<u32>)]
    pub(crate) fn double(&mut self) -> Option<u32> {
        let (double, rest) = self.rest.split_first_chunk::<4>()?;
        self.rest = rest;
        Some(u32::from_le_bytes(*double))
    }

    /// 次の長さ付きの文字列 (長さの 1 バイトと、その数のバイト)。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ `None`
    /// - 後: 長さのバイトを除いた中身で、位置がその後ろへ進む @test(fields_are_little_endian_and_in_order) @kani(fields_never_pass_the_end)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 中身はファイルのバイトのまま (どの値でもありうる)
    #[flux_rs::spec(fn(&mut Self) -> Option<&[u8]>)]
    pub(crate) fn counted(&mut self) -> Option<&'a [u8]> {
        let len = self.byte()?;
        self.bytes(usize::from(len))
    }

    /// 次の 0 で終わる文字列。
    ///
    /// # 契約
    /// - 拒む: 残りに 0 が無ければ `None` で、動かない
    /// - 後: 終わりの 0 を除いた中身で、位置が 0 の後ろへ進む @test(menus_of_any_shape_are_widened)
    /// - 変える: self.rest
    ///
    /// 篩型で絞らない: 中身はファイルのバイトのまま (どの値でもありうる)
    #[flux_rs::spec(fn(&mut Self) -> Option<&[u8]>)]
    pub(crate) fn text(&mut self) -> Option<&'a [u8]> {
        let end = self.rest.iter().position(|byte| *byte == 0)?;
        let text = self.bytes(end)?;
        self.byte()?;
        Some(text)
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

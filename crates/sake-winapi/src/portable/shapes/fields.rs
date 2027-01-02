//! 幅ごとの形を持つ引数の、大きさと欄の読み書き。

use sake_win64::types::structure;

use super::{HandlesIn, IconInfoIn, IconInfoOut, PaintStructAt, SecurityIn, WndClassIn};
use crate::portable::Lost;
use crate::word::Word;

impl WndClassIn {
    /// 型情報の表の構造体 `name` の、呼んだ幅での大きさ。表に無ければ `None`。
    ///
    /// # 契約
    /// - 後: 32 ビットと 64 ビットのそれぞれの大きさ @test(a_window_class_is_read_at_its_width)
    #[must_use]
    pub fn size(self, name: &str) -> Option<usize> {
        structure(name).map(|layout| match self.width {
            Word::Narrow => layout.narrow,
            Word::Wide => layout.wide,
        })
    }

    /// 読んだ `bytes` を、32 ビットの構造体 `name` の並びにする。表に無い名前と、長さが違うものは [`Lost::Length`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらない番地か値なら [`Lost`] @test(a_window_class_is_read_at_its_width)
    /// - 後: 32 ビットの呼び出しのものはそのまま @test(a_window_class_is_read_at_its_width)
    pub fn narrowed(self, name: &str, bytes: Vec<u8>) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(bytes),
            Word::Wide => structure(name).ok_or(Lost::Length)?.to_narrow(&bytes),
        }
    }
}

impl IconInfoIn {
    /// 呼んだ幅の ICONINFO の大きさ。型情報の表に無ければ `None`。
    ///
    /// # 契約
    /// - 後: 32 ビットは 20、64 ビットは 32 @test(icon_info_is_read_at_its_width)
    #[must_use]
    pub fn size(self) -> Option<usize> {
        structure("ICONINFO").map(|layout| match self.width {
            Word::Narrow => layout.narrow,
            Word::Wide => layout.wide,
        })
    }

    /// 読んだ `bytes` を 32 ビットの ICONINFO の並びにする。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、32 ビットに収まらないハンドルなら [`Lost`] @test(icon_info_is_read_at_its_width)
    /// - 後: 32 ビットの呼び出しのものはそのまま @test(icon_info_is_read_at_its_width)
    pub fn narrowed(self, bytes: Vec<u8>) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(bytes),
            Word::Wide => structure("ICONINFO").ok_or(Lost::Length)?.to_narrow(&bytes),
        }
    }
}

impl IconInfoOut {
    /// 32 ビットの ICONINFO の並び `narrow` を、呼んだ幅で書くバイトにする。
    ///
    /// # 契約
    /// - 拒む: `narrow` が構造体の長さでなければ [`Lost::Length`] @test(icon_info_is_written_at_its_width)
    /// - 後: 32 ビットの呼び出しにはそのまま、64 ビットには欄を広げた並び @test(icon_info_is_written_at_its_width)
    pub fn encoded(self, narrow: &[u8]) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(narrow.to_vec()),
            Word::Wide => {
                let layout = structure("ICONINFO").ok_or(Lost::Length)?;
                let mut wide = vec![0; layout.wide];
                layout.to_wide(narrow, &mut wide)?;
                Ok(wide)
            }
        }
    }
}

impl PaintStructAt {
    /// 32 ビットの PAINTSTRUCT の先頭 `head` (rgbReserved の前まで) を、呼んだ幅で書くバイトにする。
    ///
    /// # 契約
    /// - 拒む: `head` が構造体より長ければ [`Lost::Length`] @test(a_paint_struct_is_written_at_its_width)
    /// - 後: 32 ビットの呼び出しには `head` のまま (rgbReserved は書かない)。64 ビットには残りを 0 にした構造体の全体 @test(a_paint_struct_is_written_at_its_width)
    pub fn encoded(self, head: &[u8]) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(head.to_vec()),
            Word::Wide => {
                let layout = structure("PAINTSTRUCT").ok_or(Lost::Length)?;
                let mut narrow = vec![0; layout.narrow];
                narrow.get_mut(..head.len()).ok_or(Lost::Length)?.copy_from_slice(head);
                let mut wide = vec![0; layout.wide];
                layout.to_wide(&narrow, &mut wide)?;
                Ok(wide)
            }
        }
    }
}

impl SecurityIn {
    /// NULL か。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.at.get() == 0
    }
}

impl HandlesIn {
    /// 一つの要素のバイト数。
    #[must_use]
    pub const fn stride(self) -> usize {
        match self.width {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    /// 読んだバイト `bytes` のハンドルの並び。64 ビットの要素は下の 32 ビットがハンドル。
    #[must_use]
    pub fn handles(self, bytes: &[u8]) -> Vec<u32> {
        bytes.chunks_exact(self.stride()).filter_map(|element| element.first_chunk()).map(|low| u32::from_le_bytes(*low)).collect()
    }
}

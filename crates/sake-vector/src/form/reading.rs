//! ビットマップとして読める形式。描き先にできる形式より広い。

use super::{Format, IGNORED};

/// DXGI_FORMAT_B8G8R8X8_UNORM。
pub const BGRX: u32 = 88;

impl Format {
    /// ビットマップとして読める形式の、青・緑・赤・透けのある位置。透けを見ない BGRX は読めるが描く先にはしない。
    ///
    /// # 契約
    /// - 拒む: [`Format::order`] の形式と、透けを見ない BGRX の他は `None`
    /// - 後: BGRX は 0 1 2 3、他は [`Format::order`] @test(sake_vector::form::tests::only_opaque_bgrx_is_read_but_not_painted) @test(sake::guests d2dbgrx::the_default_host_matches_windows)
    #[must_use]
    pub const fn read_order(self) -> Option<[usize; 4]> {
        match (self.code, self.alpha) {
            (BGRX, IGNORED) => Some([0, 1, 2, 3]),
            _ => self.order(),
        }
    }
}

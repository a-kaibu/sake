//! SSE・SSE2 のうち、浮動小数点の値を汎用レジスタ・フラグと行き来させるもの。

use crate::ieee::Size;
use crate::inst::sse::Xmm;
use crate::inst::Place;
use crate::state::{RegBits, RegRef, Width};

use crate::sse::lanes::{lane, width};
use crate::exec::{Bus, Ctx, Done, Exit};

impl<B: Bus> Ctx<'_, B> {
    /// COMISS・UCOMISS・COMISD・UCOMISD: 比べた順を ZF・PF・CF にする (OF・SF・AF は 0)。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 順序が無ければ ZF・PF・CF、小さければ CF、等しければ ZF、大きければどれも立てない
    /// - 変える: self.sse, self.next, self.undefined, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn simd_compare_flags(&mut self, size: Size, quiet_nan_raises: bool, a: RegBits, b: Xmm) -> Result<Done, Exit> {
        let b = self.xmm(b, width(size).0, false)?;
        let a = self.old.sse.reg(a);
        let sse = self.simd();
        let update = sse.mxcsr.compare_flags(size, quiet_nan_raises, a, b).map_err(super::simd_error)?;
        self.flags(update);
        Ok(Done::NOTHING)
    }

    /// CVTSI2SS・CVTSI2SD: 32 ビットの符号付き整数を下の欄へ変換する。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外 (不正確) は #XM
    /// - 後: 下の欄を変換した値に、上の欄を `dst` のままにした
    /// - 変える: self.sse, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn convert_from_int(&mut self, size: Size, dst: RegBits, src: Place) -> Result<Done, Exit> {
        let value = self.read(Width::W32, src)?;
        self.simd().from_int(size, dst, value).map_err(super::simd_error)?;
        Ok(Done::NOTHING)
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI: 下の欄を 32 ビットの符号付き整数へ変換する。
    ///
    /// # 契約
    /// - 拒む: メモリを読めなければ `Fault`、隠していない例外は #XM
    /// - 後: 汎用レジスタ `dst` を変換した値 (範囲の外と NaN は 0x80000000) にした
    /// - 変える: self.sse, self.next, self.bus
    /// - 失敗: 変えうる self.sse, self.bus — #XM でも MXCSR のフラグは立つ。Bus の実装は失敗の理由を控えてよい
    pub(super) fn convert_to_int(&mut self, size: Size, truncate: bool, dst: RegRef, src: Xmm) -> Result<Done, Exit> {
        let (bytes, bits) = width(size);
        let value = lane(self.xmm(src, bytes, false)?, bits, 0);
        let result = self.simd().to_int(size, truncate, value).map_err(super::simd_error)?;
        self.next.set_part(dst, result);
        Ok(Done::NOTHING)
    }
}

//! 保存に書く x87 の状態の形。

use super::{Fpu, Parts};

/// 保存に書く x87 の状態。
#[derive(sake_save::Save)]
pub(super) struct Image {
    #[save(1)]
    pub(super) parts: Parts,
    #[save(2)]
    pub(super) last_opcode: u16,
    #[save(3)]
    pub(super) last_data: u32,
}

impl From<&Fpu> for Image {
    fn from(fpu: &Fpu) -> Image {
        Image { parts: fpu.parts(), last_opcode: fpu.last_opcode, last_data: fpu.last_data }
    }
}

/// x87 の持てない値 (範囲の外の TOP、状態語と制御語の書けないビット、12 ビットの FOP) を拒む。
impl TryFrom<Image> for Fpu {
    type Error = Image;

    fn try_from(image: Image) -> Result<Fpu, Image> {
        let mut fpu = Fpu { last_opcode: image.last_opcode, last_data: image.last_data, ..Fpu::INIT };
        fpu.set_parts(image.parts);
        if fpu.parts() == image.parts && image.last_opcode < 1 << 11 { Ok(fpu) } else { Err(image) }
    }
}

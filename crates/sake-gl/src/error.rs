//! glGetError の値。

use sake_save::Save;

/// 呼び出しの誤り。文脈は、前の glGetError から後の最初の一つだけを覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum GlError {
    /// GL_INVALID_ENUM。
    InvalidEnum,
    /// GL_INVALID_VALUE。
    InvalidValue,
    /// GL_INVALID_OPERATION。
    InvalidOperation,
    /// GL_STACK_OVERFLOW。
    StackOverflow,
    /// GL_STACK_UNDERFLOW。
    StackUnderflow,
    /// GL_OUT_OF_MEMORY。
    OutOfMemory,
    /// GL_INVALID_FRAMEBUFFER_OPERATION: 描けない形のフレームバッファーへの読み書き。
    InvalidFramebufferOperation,
}

impl GlError {
    /// glGetError が返す語。
    ///
    /// # 契約
    /// - 後: 0x500 から 0x505 の、種類ごとの語 @test(codes_are_the_gl_words)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{code: 0x500 <= code && code <= 0x506})]
    pub const fn code(self) -> u32 {
        match self {
            GlError::InvalidEnum => 0x500,
            GlError::InvalidValue => 0x501,
            GlError::InvalidOperation => 0x502,
            GlError::StackOverflow => 0x503,
            GlError::StackUnderflow => 0x504,
            GlError::OutOfMemory => 0x505,
            GlError::InvalidFramebufferOperation => 0x506,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GlError;

    #[test]
    fn codes_are_the_gl_words() {
        let all = [GlError::InvalidEnum, GlError::InvalidValue, GlError::InvalidOperation, GlError::StackOverflow, GlError::StackUnderflow, GlError::OutOfMemory, GlError::InvalidFramebufferOperation];
        assert_eq!(all.map(GlError::code), [0x500, 0x501, 0x502, 0x503, 0x504, 0x505, 0x506]);
    }
}

//! wglGetProcAddress が番地を返す拡張の関数 (guest/wglproc.golden で全ての名前を当てて測った)。

#[cfg(test)]
mod tests;

/// 拡張の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    /// glAddSwapHintRectWIN。
    AddSwapHintRect,
    /// glColorSubTableEXT。
    ColorSubTable,
    /// glColorTableEXT。
    ColorTable,
    /// glDrawRangeElementsWIN。
    DrawRangeElements,
    /// glGetColorTableEXT。
    GetColorTable,
    /// glGetColorTableParameterfvEXT。
    GetColorTableParameterFloat,
    /// glGetColorTableParameterivEXT。
    GetColorTableParameterInt,
}

impl Extension {
    /// 全ての拡張の関数。
    pub const ALL: [Extension; 7] = [
        Extension::AddSwapHintRect,
        Extension::ColorSubTable,
        Extension::ColorTable,
        Extension::DrawRangeElements,
        Extension::GetColorTable,
        Extension::GetColorTableParameterFloat,
        Extension::GetColorTableParameterInt,
    ];

    /// 関数の名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Extension::AddSwapHintRect => "glAddSwapHintRectWIN",
            Extension::ColorSubTable => "glColorSubTableEXT",
            Extension::ColorTable => "glColorTableEXT",
            Extension::DrawRangeElements => "glDrawRangeElementsWIN",
            Extension::GetColorTable => "glGetColorTableEXT",
            Extension::GetColorTableParameterFloat => "glGetColorTableParameterfvEXT",
            Extension::GetColorTableParameterInt => "glGetColorTableParameterivEXT",
        }
    }

    /// ドライバーの表にもあるか (guest/gl2callbuffer.golden)。
    ///
    /// # 契約
    /// - 後: glColorSubTableEXT だけ @test(only_the_exact_names_are_found)
    #[must_use]
    pub const fn in_driver(self) -> bool {
        matches!(self, Extension::ColorSubTable)
    }

    /// 名前 `name` の拡張の関数 (大文字と小文字を区別する)。
    ///
    /// # 契約
    /// - 後: 名前が全て同じ関数、無ければ `None` @test(only_the_exact_names_are_found)
    #[must_use]
    pub fn named(name: &[u8]) -> Option<Extension> {
        Extension::ALL.into_iter().find(|extension| extension.name().as_bytes() == name)
    }
}

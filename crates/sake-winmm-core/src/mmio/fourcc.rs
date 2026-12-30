//! mmio の FOURCC。

/// 名前の文字 (`text` の先頭の 4 文字。足りなければ空白) の FOURCC。
///
/// # 契約
/// - 後: 4 文字に足りない所を空白にし、`upper` なら ASCII の小文字を大文字にした、小さい端の語 @kani(winmm_fourcc_padding) @test(sake::guests mmiomem::the_default_host_matches_windows)
#[must_use]
pub fn fourcc(text: &[u8], upper: bool) -> u32 {
    let mut code = [b' '; 4];
    for (slot, byte) in code.iter_mut().zip(text) {
        *slot = if upper { byte.to_ascii_uppercase() } else { *byte };
    }
    u32::from_le_bytes(code)
}

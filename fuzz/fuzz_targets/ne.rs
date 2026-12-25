//! 任意のバイト列の NE の解析は止まらず、読めたイメージの再配置の場所と資源は外を指さない。同じバイト列を、DOS のヘッダと
//! NE の印の後ろに置いたファイルとしても読む (印を当てる所で止まらず、欄と表を早くから試す)。
#![no_main]

use libfuzzer_sys::fuzz_target;

/// 読めたイメージの位置が全て内容とファイルの中を指すことを確かめる。
fn check(file: &[u8]) {
    let Ok(image) = sake_win16::ne::parse(file) else { return };
    for segment in &image.segments {
        for relocation in &segment.relocations {
            for site in &relocation.sites {
                let start = usize::from(*site);
                assert!(segment.contents.get(start..start.saturating_add(relocation.source.width())).is_some());
            }
        }
    }
    for resource in &image.resources {
        assert!(file.get(resource.start..resource.start.saturating_add(resource.len)).is_some());
    }
}

fuzz_target!(|bytes: &[u8]| {
    check(bytes);
    let dos = [&b"MZ"[..], &[0; 0x3A], &[0x40, 0, 0, 0], b"NE"].concat();
    check(&[&dos, bytes].concat());
});

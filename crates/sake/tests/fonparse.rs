//! jvgasys.fon (NE の v2 ラスタフォント) の読み出し (crates/sake/src/win/gdi32/fon.rs)。
//! 実機のフォントのファイルが無い画面では試験できないので、読めなければ何も確かめずに終わる。

#[cfg(test)]
mod fonparse {
    use sake::win::gdi32::fon;

    /// jvgasys.fon の 'a' と 'A' (実機で描いた画素と一致することが確かめてある) を読む。
    #[test]
    fn parses_the_system_font() {
        let Ok(bytes) = std::fs::read("C:/Windows/Fonts/jvgasys.fon") else {
            return;
        };
        let font = fon::parse(&bytes).expect("jvgasys.fon は v2 のラスタフォント");
        assert_eq!(font.height, 18);
        assert_eq!(font.ascent, 16);
        assert_eq!(font.width(u32::from(b'a')), 8);
        let pixels = font.pixels(u32::from(b'a')).unwrap();
        // 実機の描画の行 6: 列 2,3,4,5 が灯る (sysdraw プローブ)。
        for x in 2..=5i64 {
            assert!(pixels.contains(&(x, 16 - 1 - 6)), "row6 col{x}");
        }
        assert!(!pixels.contains(&(0, 16 - 1 - 6)));
        // 行 11: 列 1 と 6。
        assert!(pixels.contains(&(1, 16 - 1 - 11)));
        assert!(pixels.contains(&(6, 16 - 1 - 11)));
        assert!(!pixels.contains(&(2, 16 - 1 - 11)));
        // 'A' は幅 11 — 8 列を越える画素は第 2 の面に載る (実機の描画と全行一致すると確かめた):
        // 行 2 は列 5、行 10 は横棒で列 2-8、行 12 は列 1 と 9 (列 9 は第 2 面)。
        let a = font.pixels(u32::from(b'A')).unwrap();
        assert!(a.contains(&(5, 16 - 1 - 2)), "A row2 col5");
        assert!(!a.contains(&(4, 16 - 1 - 2)));
        for x in 2..=8i64 {
            assert!(a.contains(&(x, 16 - 1 - 10)), "A row10 col{x}");
        }
        assert!(!a.contains(&(9, 16 - 1 - 10)));
        assert!(a.contains(&(1, 16 - 1 - 12)), "A row12 col1");
        assert!(a.contains(&(9, 16 - 1 - 12)), "A row12 col9 — 第 2 面");
    }
}

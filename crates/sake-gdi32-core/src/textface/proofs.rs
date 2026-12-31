//! GetTextFaceA の書く名前の証明。

/// GetTextFaceA のメモリのフォントの名前: NUL の前の ASCII の字はそのまま 1 バイトになり、ASCII でない字があれば拒む。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_face_ascii() {
    let units: [u16; 3] = kani::any();
    let got = super::ascii_face(&units);
    let end = if units[0] == 0 { 0 } else if units[1] == 0 { 1 } else if units[2] == 0 { 2 } else { 3 };
    let ascii = (0..end).all(|at| units[at] < 0x80);
    match got {
        Some(bytes) => {
            assert!(ascii);
            assert_eq!(bytes.len(), end);
            for at in 0..end {
                assert_eq!(u16::from(bytes[at]), units[at]);
            }
        }
        None => assert!(!ascii),
    }
}

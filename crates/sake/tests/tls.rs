//! 縦断シナリオ: 実行ファイルの TLS (`guest/tls.c`)。__declspec(thread) の変数はスレッドごとに初めの
//! 内容から始まり、TLS の関数は入口の前 (DLL_PROCESS_ATTACH)、新しいスレッドの開始関数の前
//! (DLL_THREAD_ATTACH)・後 (DLL_THREAD_DETACH)、ExitProcess (DLL_PROCESS_DETACH) で呼ばれる。偽の
//! ホストの様々な振る舞いの下で、標準出力と終了コードが Windows 実機 (`guest/tls.golden`) と同じで、
//! 終わった後に資源が残らない。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;

#[cfg(test)]
mod tls {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::{TLS, TLS_EXIT, TLS_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        let mut host = FakeHost::new(behavior);
        let outcome = run(&mut host, TLS, Options::default());
        if outcome.end != (End::Exited { code: TLS_EXIT, exception: None }) {
            return Err(format!("終わり方 {:?}", outcome.end));
        }
        let (got, want) = (String::from_utf8_lossy(host.stdout()), String::from_utf8_lossy(TLS_GOLDEN));
        if got != want {
            return Err(format!("標準出力が違う:\n{got}"));
        }
        if host.open_files() != 0 || !host.stderr().is_empty() {
            return Err("資源か標準エラーが残った".to_owned());
        }
        Ok(())
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも (遅れ・短い転送・重複した通知など)、TLS の関数の順と変数の値は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }

    /// `a + b` (溢れない)。
    fn add(a: usize, b: usize) -> usize {
        a.checked_add(b).unwrap()
    }

    /// `bytes` の `at` からの小さい方から読む語。
    fn word(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes.get(at..add(at, 4)).unwrap().try_into().unwrap())
    }

    /// TLS の実行ファイルの中の、TLS のディレクトリ (データディレクトリ 9) の項目と中身のファイルの位置。
    fn directory_spots() -> (usize, usize) {
        let half = |at: usize| u16::from_le_bytes(TLS.get(at..add(at, 2)).unwrap().try_into().unwrap());
        let pe = usize::try_from(word(TLS, 0x3C)).unwrap();
        let sections = usize::from(half(add(pe, 6)));
        let optional = add(pe, 24);
        let entry = add(optional, 96 + 9 * 8);
        let rva = word(TLS, entry);
        let table = add(optional, usize::from(half(add(pe, 20))));
        for index in 0..sections {
            let at = add(table, index.checked_mul(40).unwrap());
            let (start, size, raw) = (word(TLS, add(at, 12)), word(TLS, add(at, 16)), word(TLS, add(at, 20)));
            if (start..start.checked_add(size).unwrap()).contains(&rva) {
                return (entry, usize::try_from(raw.checked_add(rva.checked_sub(start).unwrap()).unwrap()).unwrap());
            }
        }
        panic!("TLS のディレクトリがどのセクションにも無い");
    }

    /// `file` の `at` へ語を書く。
    fn put(file: &mut [u8], at: usize, value: u32) {
        file.get_mut(at..add(at, 4)).unwrap().copy_from_slice(&value.to_le_bytes());
    }

    /// 仮想アドレス `va` から `len` バイトが、基底 `base`・大きさ `size` のイメージの中にある。
    fn inside(va: u32, len: u32, base: u32, size: u32) -> bool {
        va.checked_sub(base).and_then(|at| at.checked_add(len)).is_some_and(|end| end <= size)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

        /// TLS のディレクトリの中身がどんな値でも、解析は止まらず、受け付けたなら指す先はイメージの中で、
        /// 受け付けないなら壊れた TLS (Defect::Tls) か扱わないアラインメントになる。
        #[test]
        fn any_tls_directory_is_checked(fields in proptest::array::uniform6(any::<u32>()), keep in proptest::array::uniform6(any::<bool>()), len in 0u32..40) {
            let (entry, at) = directory_spots();
            let mut file = TLS.to_vec();
            for (index, (value, kept)) in fields.iter().zip(keep).enumerate() {
                if !kept {
                    put(&mut file, add(at, index.checked_mul(4).unwrap()), *value);
                }
            }
            put(&mut file, add(entry, 4), len);
            match sake::pe::parse(&file) {
                // 長さ 0 のディレクトリは無いのと同じ。
                Ok(image) if len == 0 => prop_assert_eq!(image.tls, None),
                Ok(image) => {
                    let tls = image.tls.unwrap();
                    prop_assert!(len >= 24);
                    let (base, size) = (image.preferred_base, image.size());
                    prop_assert!(tls.start <= tls.end && inside(tls.start, tls.end.checked_sub(tls.start).unwrap(), base, size));
                    prop_assert!(inside(tls.index, 4, base, size));
                    prop_assert!(tls.callbacks == 0 || inside(tls.callbacks, 4, base, size));
                }
                Err(sake::pe::PeError::Malformed(sake::pe::Defect::Tls)) => {}
                Err(sake::pe::PeError::Unsupported(sake::pe::Feature::TlsAlignment(align))) => prop_assert!(align > 4096),
                Err(other) => prop_assert!(false, "{:?}", other),
            }
        }
    }

    /// 短すぎる TLS のディレクトリは壊れたファイル。
    #[test]
    fn a_short_tls_directory_is_malformed() {
        let (entry, _) = directory_spots();
        let mut file = TLS.to_vec();
        put(&mut file, add(entry, 4), 23);
        assert_eq!(sake::pe::parse(&file).err(), Some(sake::pe::PeError::Malformed(sake::pe::Defect::Tls)));
    }
}

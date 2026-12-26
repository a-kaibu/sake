//! x64 から呼べる関数の表の行を読む計算。

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_win64::call::Written;
    use sake_win64::listing::row;
    use sake_win64::types::{Kind, Value, function};

    const KNOWN: [(&str, &str); 5] = [("kernel32", "WriteFile"), ("kernel32", "CreateFileW"), ("kernel32", "WaitForMultipleObjects"), ("advapi32", "OpenProcessToken"), ("userenv", "GetUserProfileDirectoryW")];
    const WRITTEN: [(&str, Written); 4] = [("-", Written::Nothing), ("always", Written::Always), ("nonzero", Written::NonZero), ("zero", Written::Zero)];

    proptest! {
        #[test]
        fn a_row_reads_back(known in 0..KNOWN.len(), written in 0..WRITTEN.len(), raw in prop::collection::vec(0..3usize, 0..4)) {
            let (module, name) = KNOWN[known];
            let (word, meaning) = WRITTEN[written];
            let list = if raw.is_empty() { "-".to_owned() } else { raw.iter().map(usize::to_string).collect::<Vec<_>>().join(",") };
            let line = format!("{module}\t{name}\t{word}\t{list}");
            let read = row(&line).unwrap();
            prop_assert_eq!((read.module, read.name, read.written), (module, name, meaning));
            let typed = function(module, name).unwrap();
            prop_assert_eq!(read.function.answer, typed.answer);
            prop_assert_eq!(read.function.params.len(), typed.params.len());
            for (at, (given, was)) in read.function.params.iter().zip(&typed.params).enumerate() {
                prop_assert_eq!(*given, if raw.contains(&at) { Value::Plain(Kind::Pointer) } else { *was });
            }
        }

        #[test]
        fn a_line_of_any_text_is_read_or_refused(line in "[a-z0-9,\t-]{0,40}") {
            prop_assert_eq!(row(&line), None);
        }
    }

    #[test]
    fn the_ansi_environment_block_is_typed_by_its_other_name() {
        let read = row("kernel32\tGetEnvironmentStringsA\t-\t-").unwrap();
        assert_eq!((read.name, Some(read.function)), ("GetEnvironmentStringsA", function("kernel32", "GetEnvironmentStrings")));
    }

    #[test]
    fn broken_rows_are_refused() {
        for broken in [
            "",
            "kernel32",
            "kernel32\tWriteFile\tsometimes\t-",
            "kernel32\tWriteFile\t-\tx",
            "kernel32\tWriteFile\t-",
            "kernel32\tWriteFile\t-\t5",
            "kernel32\tWriteFile\t-\t-\tmore",
            "kernel32\tNoSuchFunction\t-\t-",
        ] {
            assert_eq!(row(broken), None, "{broken}");
        }
    }
}

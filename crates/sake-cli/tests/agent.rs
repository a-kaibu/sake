//! `sake agent` が Linux の GUI アプリを読んで操作する。

#[cfg(test)]
mod linux {
    use std::io::Write as _;
    use std::process::{Command, Output, Stdio};

    /// `program` を `sake agent` で起こし、命令 `commands` を順に送る。
    fn drive(name: &str, program: &[u8], commands: &str) -> Output {
        let dir = sake_harness::Scratch::new(name).unwrap();
        std::fs::write(dir.join(name), program).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
            .arg("agent").arg(dir.join(name))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(commands.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        drop(dir);
        output
    }

    /// Linux の ELF の `sake agent` は、sake の X サーバーが作る画面の木を返し、名指しした欄に打ってボタンを押す。
    #[test]
    fn the_agent_drives_a_linux_gui_program() {
        let commands = "click \"Name\"\ntype Kota\nclick button \"Greet\"\nclick button \"Quit\"\n";
        let output = drive("agent-linux", sake_testkit::linux::XWINDOW, commands);
        let window = |greeting: &str, value: &str| {
            format!("window \"X greeting\" #2097153\n  drawn \"Name:\"\n{greeting}  pane \"Name\" #2097154\n{value}  button \"Greet\" #2097155\n  button \"Quit\" #2097156\n.\n")
        };
        let typed = "    drawn \"Kota\"\n";
        let expected = [window("", ""), window("", ""), window("", typed), window("  drawn \"hello Kota\"\n", typed), "exited 42\n.\n".to_owned()];
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected.concat());
        assert_eq!(String::from_utf8_lossy(&output.stderr), "hello Kota\n");
        assert_eq!(output.status.code(), Some(42));
    }

    /// アクセシビリティ (AT-SPI) で部品を知らせるアプリは、欄を本物のポインタで押して打ち、ボタンは名指しの動作で押し、欄の中身は置き換える。
    #[test]
    fn the_agent_drives_a_program_that_names_its_parts() {
        let commands = "click edit \"Name:\"\ntype ab\nclick button \"Greet\"\nset edit \"hello ab\" xyz\nclick button \"Quit\"\n";
        let output = drive("agent-atspi", sake_testkit::linux::ATSPI, commands);
        let window = |label: &str, value: &str| format!("window \"AT greeting\" #2\n  text \"{label}\" #3\n  edit \"{label}\" #4 value=\"{value}\"\n  button \"Greet\" #5\n  button \"Quit\" #6\n.\n");
        let expected = [window("Name:", ""), window("Name:", ""), window("Name:", "ab"), window("hello ab", "ab"), window("hello ab", "xyz"), "exited 42\n.\n".to_owned()];
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected.concat(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(output.status.code(), Some(42));
    }
}

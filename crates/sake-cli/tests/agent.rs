//! `sake agent` が Windows と Linux と Mac の GUI アプリを読んで操作する。

mod common;

use sake_nib::{Reference, Value};

#[cfg(test)]
#[path = "../../sake-nib/src/tests/writing.rs"]
mod writing;

#[cfg(test)]
#[path = "../../sake-nib/src/tests/record.rs"]
mod record;

#[cfg(test)]
mod linux {
    use std::io::Write as _;
    use std::process::{Command, Output, Stdio};

    /// `program` を `sake agent` で起こし、命令 `commands` を順に送る。
    fn drive(name: &str, program: &[u8], arguments: &[&str], commands: &str) -> Output {
        let dir = sake_harness::Scratch::new(name).unwrap();
        std::fs::write(dir.join(name), program).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
            .arg("agent").arg(dir.join(name)).arg("--").args(arguments)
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
        let output = drive("agent-linux", sake_testkit::linux::XWINDOW, &[], commands);
        let window = |greeting: &str, value: &str| {
            format!("window \"X greeting\" #2097153\n  drawn \"Name:\"\n{greeting}  pane \"Name\" #2097154\n{value}  button \"Greet\" #2097155\n  button \"Quit\" #2097156\n.\n")
        };
        let typed = "    drawn \"Kota\"\n";
        let expected = [window("", ""), window("", ""), window("", typed), window("  drawn \"hello Kota\"\n", typed), "exited 42\n.\n".to_owned()];
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected.concat());
        assert_eq!(String::from_utf8_lossy(&output.stderr), "hello Kota\n");
        assert_eq!(output.status.code(), Some(42));
    }

    /// `key` は文字を持たないキーと、押しながら打つ組を、フォーカスのある所に打つ。
    #[test]
    fn the_agent_presses_keys_in_a_linux_gui_program() {
        let commands = "click \"Name\"\ntype zz\nkey ctrl+u\ntype Kotab\nkey Backspace\nkey Enter\nclick button \"Quit\"\n";
        let output = drive("agent-linux-keys", sake_testkit::linux::XWINDOW, &[], commands);
        assert_eq!(String::from_utf8_lossy(&output.stderr), "hello Kota\n", "{}", String::from_utf8_lossy(&output.stdout));
        assert_eq!(output.status.code(), Some(42));
    }

    /// アクセシビリティ (AT-SPI) で部品を知らせるアプリは、欄を本物のポインタで押して打ち、ボタンは名指しの動作で押し、欄の中身は置き換える。
    /// キャレットの点滅のように時限で起き続けても、次の時限が先にある所で落ち着く (`busy` と書かない)。
    #[test]
    fn the_agent_drives_a_program_that_names_its_parts() {
        let commands = "click edit \"Name:\"\ntype ab\nclick button \"Greet\"\nset edit \"hello ab\" xyz\nclick menuitem \"Open\"\nclick button \"Quit\"\n";
        let window = |label: &str, value: &str| format!("window \"AT greeting\" #2\n  text \"{label}\" #3\n  edit \"{label}\" #4 value=\"{value}\"\n  button \"Greet\" #5\n  button \"Quit\" #6\n  menuitem \"Open\" #7\n  button \"Freeze\" #8\n.\n");
        let expected = [window("Name:", ""), window("Name:", ""), window("Name:", "ab"), window("hello ab", "ab"), window("hello ab", "xyz"), window("hello ab", "xyz"), "exited 42\n.\n".to_owned()];
        for arguments in [&[][..], &["blink"]] {
            let output = drive("agent-atspi", sake_testkit::linux::ATSPI, arguments, commands);
            assert_eq!(String::from_utf8_lossy(&output.stdout), expected.concat(), "{}", String::from_utf8_lossy(&output.stderr));
            assert_eq!(String::from_utf8_lossy(&output.stderr), "hello ab\nchosen\n");
            assert_eq!(output.status.code(), Some(42));
        }
    }

    /// アプリがバスに応えなくなって長い時限で待ち続けても、`sake agent` は `busy` と書いて次の命令へ進む。
    #[test]
    fn the_agent_gives_up_on_a_program_that_stops_answering() {
        let output = drive("agent-atspi-frozen", sake_testkit::linux::ATSPI, &[], "click button \"Freeze\"\nquit\n");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("\nbusy\n"), "{stdout}\n{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[cfg(test)]
mod windows {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    use super::common::fonts_in;

    /// ゲスト `exe` を `sake agent` で動かして `commands` を渡し、終了コード 42 まで進んだ実行の標準出力と標準エラー出力。
    fn agent_answers(name: &str, exe: &[u8], commands: &str) -> std::io::Result<(String, String)> {
        let dir = sake_harness::Scratch::new(name)?;
        let fonts = fonts_in(&dir.join("."))?;
        let path = dir.join(format!("{name}.exe"));
        std::fs::write(&path, exe)?;
        let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
            .arg("agent").arg(&path).arg("--fonts").arg(&fonts).args(["--codepage", "1252"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        child.stdin.take().ok_or_else(|| std::io::Error::other("標準入力が無い"))?.write_all(commands.as_bytes())?;
        let output = child.wait_with_output()?;
        drop(dir);
        let (stdout, stderr) = (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
        if output.status.code() != Some(42) || !stdout.ends_with("exited 42\n.\n") {
            return Err(std::io::Error::other(format!("{:?}\n{stdout}\n{stderr}", output.status)));
        }
        Ok((stdout, stderr))
    }

    /// `sake agent` はスクリーンショット無しで画面の木を文字で返し、名指しした部品を押す。モーダルの MessageBoxA の間は
    /// 持ち主の部品が使えないと木に載り、合う部品が二つある名前は番号で選ぶまで押さない。
    #[test]
    fn the_agent_reads_the_screen_and_presses_buttons() {
        let (stdout, stderr) = agent_answers("agent", sake_testkit::AGENTAPP, "click drawn \"Stage 1\"\nclick \"Send news\"\nclick button \"About\"\nclick \"OK\"\nclick #65554\nclick #65550\ntype Kota\nclick \"OK\"\n").unwrap();
        let window = |disabled: &str, checkbox: &str, about: &str, edit: &str, value: &str| {
            format!(
                "window \"Sign up\" #65538{disabled}\n  drawn \"Stage 1\"{disabled}\n  drawn \"Score 5\"{disabled}\n  text \"Get news by mail.\" #65540{disabled}\n  checkbox \"Send news\" #65542{checkbox}{disabled}\n  button \"About\" #65544{about}{disabled}\n  button \"OK\" #65546{disabled}\n  edit \"\" #65550{edit} value=\"{value}\"{disabled}\n"
            )
        };
        let modal = format!("{}dialog \"About\" #65552\n  button \"OK\" #65554 [default] [focused]\n  text \"Agent test app\" #65556\n", window(" [disabled]", " [checked]", " [default]", "", ""));
        let expected = [
            format!("{}.\n", window("", "", "", "", "")),
            format!("{}.\n", window("", " [focused]", "", "", "")),
            format!("{}.\n", window("", " [checked] [focused]", "", "", "")),
            format!("{modal}.\n"),
            "error: \"OK\" に合う部品が複数ある: #65546 #65554\n.\n".to_owned(),
        ];
        assert!(stdout.starts_with(&expected.concat()), "{stdout}");
        assert!(stdout.contains("edit \"\" #65550 value=\"Kota\" [focused]\n"), "{stdout}");
        assert_eq!(stderr, "stage\r\nnews on\r\nabout\r\nabout closed\r\nname=Kota\r\nok\r\n");
    }

    /// `sake agent` の `menu` はメニューの項目を名前で選ぶ。行の項目、下の一覧の中の項目、区切りを越えた先の項目に届き、
    /// 灰色の項目は選ばず、開いたメニューは開いたままで、次の命令はその中から選ぶ。
    #[test]
    fn the_agent_chooses_menu_items_by_name() {
        let (stdout, stderr) = agent_answers("agentmenu", sake_testkit::AGENTMENU, "menu \"Go\"\nmenu \"File\" \"New\"\nmenu \"File\" \"Recent\" \"b.txt\"\nmenu \"File\" \"Gray\"\nmenu \"New\"\nmenu \"File\"\nmenu \"Recent\"\nmenu \"a.txt\"\nmenu \"File\" \"Exit\"\n").unwrap();
        assert!(stdout.contains("error: \"Gray\" は使えない状態\n.\n"), "{stdout}");
        assert!(stdout.contains("undrawn-menu \"\""), "{stdout}");
        assert_eq!(stderr, "go\r\nnew\r\nb.txt\r\nnew\r\na.txt\r\nexit\r\n", "{stdout}");
    }

    /// `sake agent` の画面の木は、選ぶ欄の一覧の項目を名前と選びで書く。
    #[test]
    fn the_agent_reads_combo_box_choices() {
        let (stdout, stderr) = agent_answers("agentlist", sake_testkit::AGENTLIST, "tree\nclick button \"Close\"\n").unwrap();
        for line in ["listitem \"Red\"", "listitem \"Blue\""] {
            assert!(stdout.contains(line), "{line}: {stdout}");
        }
        assert!(stdout.lines().any(|line| line.contains("listitem \"Green\"") && line.contains("[selected]")), "{stdout}");
        assert_eq!(stderr, "close\r\n", "{stdout}");
    }

    /// `sake agent` はタブの見出しを、選びと一緒に読み、名前で押して選ぶ。
    #[test]
    fn the_agent_chooses_a_tab_by_name() {
        let (stdout, stderr) = agent_answers("agenttab", sake_testkit::AGENTTAB, "tree\nclick tab \"Advanced\"\n").unwrap();
        assert!(stdout.lines().any(|line| line.contains("tab \"General\"") && line.contains("[selected]")), "{stdout}");
        assert_eq!(stderr, "selected=0x00000002\r\n", "{stdout}");
    }
}

#[cfg(test)]
mod mac {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    use super::record;

    /// `.app` の束は `Info.plist` の実行ファイルを起動し、主の nib の窓を画面の木で返し、名指ししたボタンを押せる。
    #[test]
    fn the_agent_drives_a_mac_application_bundle() {
        let dir = sake_harness::Scratch::new("agent-mac-bundle").unwrap();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
        let program = sake_guestbuild::mac::objc(&source, &dir.join("made"), "agentapp", false).unwrap();
        let app = dir.join("Demo.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::create_dir_all(app.join("Contents/Resources")).unwrap();
        std::fs::write(app.join("Contents/MacOS/appkit-appmain"), program).unwrap();
        std::fs::copy(source.join("appmain.plist"), app.join("Contents/Info.plist")).unwrap();
        let nib = record::read(include_str!("../../sake-nib/testdata/appkit-appmain.nib.txt")).bytes();
        std::fs::write(app.join("Contents/Resources/MainMenu.nib"), nib).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sake")).arg("agent").arg(&app).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(b"click button \"Quit\"\n").unwrap();
        let output = child.wait_with_output().unwrap();
        drop(dir);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.starts_with("window \"Main\""), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
        assert!(stdout.ends_with("exited 0\n.\n"), "{stdout}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "quit pressed\n");
        assert_eq!(output.status.code(), Some(0));
    }
}

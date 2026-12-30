//! 16 ビットのゲストの命令を足す。

use super::*;

impl Program {
    /// 即値を積む。
    pub fn push(&mut self, value: u16) {
        self.with_word(&[0x68], value);
    }

    /// 32 ビットの即値を積む (上位が先)。
    pub fn push_long(&mut self, value: u32) {
        let [a, b, c, d] = value.to_le_bytes();
        self.push(u16::from_le_bytes([c, d]));
        self.push(u16::from_le_bytes([a, b]));
    }

    /// 自動データの位置 `at` の語を積む。
    pub fn push_at(&mut self, at: u16) {
        self.with_word(&[0xFF, 0x36], at);
    }

    /// 自動データの位置 `at` を指す far ポインターを積む。
    pub fn push_far(&mut self, at: u16) {
        self.raw(&[0x1E]);
        self.push(at);
    }

    /// 自動データの位置 `at` の far ポインター (下位が先) を積む。
    pub fn push_far_at(&mut self, at: u16) {
        self.push_at(at.wrapping_add(2));
        self.push_at(at);
    }

    /// import した関数を呼ぶ。
    pub fn call(&mut self, module: &'static str, name: &'static str) {
        self.raw(&[0x9A]);
        self.import(FAR, module, name);
        self.raw(&[0xFF, 0xFF, 0, 0]);
    }

    /// 自動データの位置 `at` の語 (ハンドル) 一つを渡して、import した関数を呼ぶ。
    pub fn call_on(&mut self, module: &'static str, name: &'static str, at: u16) {
        self.push_at(at);
        self.call(module, name);
    }

    /// レジスタを自動データの位置 `at` へ書く。
    pub fn store(&mut self, reg: Word, at: u16) {
        self.with_word(&[0x89, reg.direct()], at);
    }

    /// 自動データの位置 `at` へ即値を書く。
    pub fn put(&mut self, at: u16, value: u16) {
        self.with_word(&[0xC7, 0x06], at);
        self.raw(&value.to_le_bytes());
    }

    /// 自動データの位置 `at` へ、`label` の far の番地を書く。
    pub fn put_label(&mut self, at: u16, label: Label) {
        self.with_word(&[0xC7, 0x06], at);
        self.jumps.push((self.code.len(), label, false));
        self.raw(&[0, 0]);
        // MOV [at + 2], CS
        self.with_word(&[0x8C, 0x0E], at.wrapping_add(2));
    }

    /// 直前の比べる命令で等しくなければ、次の番号で終わる。
    fn check(&mut self) {
        self.outgrown |= self.checks == u8::MAX;
        self.checks = self.checks.wrapping_add(1);
        // JE +5; MOV AX, 4Cxx; INT 21h
        self.raw(&[0x74, 0x05, 0xB8, self.checks, 0x4C, 0xCD, 0x21]);
    }

    /// レジスタが `value` であることを確かめる。
    pub fn expect(&mut self, reg: Word, value: u16) {
        // CMP r/m16, imm16
        self.with_word(&[0x81, 0xF8 | reg.number()], value);
        self.check();
    }

    /// レジスタが自動データの位置 `at` の語と等しいことを確かめる。
    pub fn expect_same(&mut self, reg: Word, at: u16) {
        self.with_word(&[0x3B, reg.direct()], at);
        self.check();
    }

    /// 自動データの位置 `at` から `bytes` が並ぶことを確かめる。
    pub fn expect_data(&mut self, at: u16, bytes: &[u8]) {
        for (at, byte) in (at..).zip(bytes) {
            // CMP BYTE [at], byte
            self.with_word(&[0x80, 0x3E], at);
            self.raw(&[*byte]);
            self.check();
        }
    }

    /// 直前の比べる命令で等しいことを確かめる (命令は [`Program::raw`] で足す)。
    pub fn expect_equal(&mut self) {
        self.check();
    }

    /// 新しい飛び先。
    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len().saturating_sub(1))
    }

    /// 飛び先をここに決める。
    pub fn place(&mut self, label: Label) {
        if let Some(place) = self.labels.get_mut(label.0) {
            *place = Some(self.code.len());
        }
    }

    fn jump_with(&mut self, head: &[u8], label: Label) {
        self.raw(head);
        self.jumps.push((self.code.len(), label, true));
        self.raw(&[0, 0]);
    }

    /// 飛ぶ。
    pub fn jump(&mut self, label: Label) {
        self.jump_with(&[0xE9], label);
    }

    /// 直前の比べる命令で等しくなければ飛ぶ。
    pub fn jump_unless_equal(&mut self, label: Label) {
        self.jump_with(&[0x0F, 0x85], label);
    }

    /// 終了コード `code` で終わる。
    pub fn exit(&mut self, code: u8) {
        self.raw(&[0xB8, code, 0x4C, 0xCD, 0x21]);
    }

    /// ウィンドウの手続きの頭: BP の枠を作り、AX で受け取った自動データを DS へ入れる。引数は \[BP+6\] が lParam、
    /// \[BP+10\] が wParam、\[BP+12\] がメッセージ、\[BP+14\] がウィンドウ。
    pub fn enter_procedure(&mut self) {
        self.raw(&[0x55, 0x8B, 0xEC, 0x1E, 0x8E, 0xD8]);
    }

    /// ウィンドウの手続きを終える (値は DX:AX に入れておく)。
    pub fn leave_procedure(&mut self) {
        self.raw(&[0x1F, 0x5D, 0xCA, 0x0A, 0x00]);
    }

    /// メッセージが `message` でなければ `next` へ飛ぶ。
    pub fn unless_message(&mut self, message: u16, next: Label) {
        self.with_word(&[0x81, 0x7E, 0x0C], message);
        self.jump_unless_equal(next);
    }

    /// 手続きの引数 \[BP+at\] の語を積む。
    pub fn push_argument(&mut self, at: u8) {
        self.raw(&[0xFF, 0x76, at]);
    }

    /// 手続きの引数 \[BP+at\] の語を AX へ読む。
    pub fn argument(&mut self, at: u8) {
        self.raw(&[0x8B, 0x46, at]);
    }

    /// 手続きの引数を全て `USER.DefWindowProc` へ渡して呼ぶ。
    pub fn default_procedure(&mut self) {
        for at in [14, 12, 10, 8, 6] {
            self.push_argument(at);
        }
        self.call("USER", "DEFWINDOWPROC");
    }
}

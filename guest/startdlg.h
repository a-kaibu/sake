/*
 * 体験版 206195984562 (WinRAR の自己解凍書庫) の STARTDLG と同じ並びのダイアログ (guest/dlgstart.rc) を見せるゲスト (guest/dlgstart.c・
 * guest/sfxpress.c) の共通の部分: 使う関数、像、説明の子ウィンドウ (host) とその中の孫 (shell)、届いたメッセージと状態の書き方、ボタン 1 の押し方。
 */
#ifndef STARTDLG_H
#define STARTDLG_H

#include "dlgwatch.h"

static LRESULT CALLBACK host_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard("host", hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK shell_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    heard("shell", hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 左の像: 縦に変わる色の 93 × 120 のビットマップ。 */
static HBITMAP picture(void) {
    BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    DWORD *bits = NULL;
    HBITMAP bitmap;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        raw[i] = 0;
    }
    *(DWORD *)&raw[0] = 40;
    *(LONG *)&raw[4] = 93;
    *(LONG *)&raw[8] = -120;
    *(DWORD *)&raw[12] = 1u | 32u << 16;
    bitmap = CreateDIBSection(NULL, &info, 0, (LPVOID *)&bits, NULL, 0);
    for (i = 0; i < 93u * 120u; i++) {
        bits[i] = 0x102030u + (i / 93u / 30u) * 0x202020u;
    }
    return bitmap;
}

static HWND window(LPCSTR class_name, DWORD style, int x, int y, HWND parent) {
    return CreateWindowExA(0, class_name, NULL, style, x, y, 461, 198, parent, NULL, GetModuleHandleA(NULL), NULL);
}

static void state(const char *name) {
    DWORD from = MARK, to = MARK;
    HWND edit = GetWindow(GetDlgItem(dialog, 101), 5u);
    put(name);
    put(" active=");
    put_hex((DWORD)(GetActiveWindow() == dialog));
    put(" foreground=");
    put_hex((DWORD)(GetForegroundWindow() == dialog));
    put(" focus=");
    word((DWORD)GetFocus());
    SendMessageA(edit, EM_GETSEL, (WPARAM)&from, (LPARAM)&to);
    put(" selected=");
    put_hex(from);
    put(",");
    put_hex(to);
    put(" default=");
    put_hex((DWORD)GetWindowLongA(GetDlgItem(dialog, 1), -16));
    put("\r\n");
    screen_rect("rect", dialog);
}

static void button(UINT msg) {
    RECT r;
    HWND target = GetDlgItem(dialog, 1);
    GetClientRect(target, &r);
    PostMessageA(target, msg, msg == WM_LBUTTONDOWN ? 1 : 0, (LPARAM)(((DWORD)(r.bottom / 2) << 16) | (DWORD)(r.right / 2)));
}

static ATOM register_class(LPCSTR name, WNDPROC proc, HBRUSH background) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = background;
    wc.menu_name = NULL;
    wc.class_name = name;
    return RegisterClassA(&wc);
}

/* 説明の欄の親子のウィンドウを作り、孫にフォーカスを当てて前面にする。隠れたまま活性になるときのメッセージは guest/hidfocus.c と
 * guest/dlgheld.c が確かめる。前面を取れるかは前のプロセスで変わる (CI の実機は取れない) ので、書かずに前面にしておく (この
 * プロセスが最後の入力を受けている)。 */
static void prepare(void) {
    SendMessageA(GetDlgItem(dialog, 105), STM_SETIMAGE, 0, (LPARAM)picture());
    SetWindowTextA(GetDlgItem(dialog, 101), "C:\\");
    host = window("SakeHost", 0x50000000u, 130, 15, dialog);
    shell = window("SakeShell", 0x56010000u, 0, 0, host);
    logging = 0;
    line("input", take_last_input());
    SetFocus(shell);
    line("front", (DWORD)SetForegroundWindow(dialog));
    logging = 1;
}

#endif

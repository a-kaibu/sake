/*
 * ウィンドウの題名を読む縦断シナリオ (user32 の GetWindowTextA・GetWindowTextLengthA)。吉里吉里2 (VCL の
 * TApplication) は起動で自分のウィンドウの題名を GetWindowTextA で読む。
 *
 * - 自分のスレッドのウィンドウ: 入れ物が足りるとき、短いとき (3 と 1)、0 のとき、題名が空のとき、題名を
 *   SetWindowTextA で替えた後。答え、入れ物の中身 (0xEE で埋めておく)、最後のエラー、窓の手続きに来た
 *   WM_GETTEXT・WM_GETTEXTLENGTH の wparam。
 * - 手続きが WM_GETTEXT に自分で答えるウィンドウ (題名 "c" の手続きは "XYZ" を書いて 3 を返す)。
 * - 手続きが WM_GETTEXT に何も書かずに 0 を返すウィンドウ (題名 "s"): GetWindowTextA が送る前に入れ物の先頭を 0 に
 *   するか (大きさ 16 と -1)。
 * - 壊したウィンドウ、NULL。
 * - GetWindowTextA を通さず SendMessageA で送る WM_GETTEXT (大きさ -1・0・2): 既定の処理が何を書くか。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int size);
IMPORT int WINAPI GetWindowTextLengthA(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);

#define MARK 1234u
#define WS_POPUP 0x80000000u
#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu

static HWND custom;
static HWND silent;
static char seen[200];
static DWORD seen_len;

static void note(const char *text) {
    DWORD i;
    for (i = 0; text[i] != 0 && seen_len < sizeof seen - 1; i++) {
        seen[seen_len++] = text[i];
    }
    seen[seen_len] = 0;
}

static void note_hex(DWORD value) {
    char digits[11];
    DWORD i;
    digits[0] = '0';
    digits[1] = 'x';
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        digits[2 + i] = (char)(nibble < 10 ? '0' + nibble : 'a' + nibble - 10);
    }
    digits[10] = 0;
    note(digits);
}

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_GETTEXT || msg == WM_GETTEXTLENGTH) {
        note(msg == WM_GETTEXT ? " gettext=" : " length=");
        note_hex((DWORD)wparam);
        if (hwnd == silent && msg == WM_GETTEXT) {
            return 0;
        }
        if (hwnd == custom && msg == WM_GETTEXT) {
            char *out_text = (char *)lparam;
            out_text[0] = 'X';
            out_text[1] = 'Y';
            out_text[2] = 'Z';
            out_text[3] = 0;
            return 3;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void text(const char *name, HWND hwnd, int size) {
    char buffer[16];
    int answer;
    int i;
    for (i = 0; i < 16; i++) {
        buffer[i] = (char)0xEE;
    }
    seen_len = 0;
    seen[0] = 0;
    SetLastError(MARK);
    answer = GetWindowTextA(hwnd, buffer, size);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" buffer=");
    for (i = 0; i < 8; i++) {
        put_hex((unsigned char)buffer[i]);
        put(i < 7 ? "," : "");
    }
    put(seen);
    put("\r\n");
}

static void text_length(const char *name, HWND hwnd) {
    int answer;
    seen_len = 0;
    seen[0] = 0;
    SetLastError(MARK);
    answer = GetWindowTextLengthA(hwnd);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(seen);
    put("\r\n");
}

/* GetWindowTextA を通さずに WM_GETTEXT を SendMessageA で送る (入れ物は 0xEE で埋めたまま)。 */
static void direct(const char *name, HWND hwnd, DWORD size) {
    char buffer[16];
    LRESULT answer;
    int i;
    for (i = 0; i < 16; i++) {
        buffer[i] = (char)0xEE;
    }
    seen_len = 0;
    seen[0] = 0;
    SetLastError(MARK);
    answer = SendMessageA(hwnd, WM_GETTEXT, size, (LPARAM)buffer);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" buffer=");
    for (i = 0; i < 4; i++) {
        put_hex((unsigned char)buffer[i]);
        put(i < 3 ? "," : "");
    }
    put(seen);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND own;
    HWND empty;
    HWND gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wintext: start\r\n");
    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "wintext";
    RegisterClassA(&wc);
    own = CreateWindowExA(0, "wintext", "Hello", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    empty = CreateWindowExA(0, "wintext", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    custom = CreateWindowExA(0, "wintext", "c", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    silent = CreateWindowExA(0, "wintext", "s", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    gone = CreateWindowExA(0, "wintext", "g", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
    DestroyWindow(gone);

    text("own", own, 16);
    text("own.short", own, 3);
    text("own.one", own, 1);
    text("own.zero", own, 0);
    text("own.negative", own, -1);
    text_length("length.own", own);
    text("empty", empty, 16);
    text_length("length.empty", empty);
    text("custom", custom, 16);
    text_length("length.custom", custom);
    text("silent", silent, 16);
    text("silent.negative", silent, -1);
    text("silent.zero", silent, 0);
    text("gone", gone, 16);
    text_length("length.gone", gone);
    text("null", NULL, 16);
    SetWindowTextA(own, "Changed title");
    text("changed", own, 16);
    text("changed.cut", own, 8);
    text_length("length.changed", own);
    direct("direct.negative", own, 0xFFFFFFFFu);
    direct("direct.zero", own, 0);
    direct("direct.two", own, 2);

    DestroyWindow(own);
    DestroyWindow(empty);
    DestroyWindow(custom);
    DestroyWindow(silent);
    put("wintext: exit\r\n");
    ExitProcess(42);
}

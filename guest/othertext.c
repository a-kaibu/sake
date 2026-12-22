/*
 * 別のスレッドのウィンドウの題名を読む縦断シナリオ (user32 の GetWindowTextA・GetWindowTextLengthA)。体験版 a3fd の主スレッドは、
 * 窓のスレッドが作ったウィンドウの題名を GetWindowTextA で読む。
 *
 * 窓のスレッドはウィンドウを作って GetMessageA で待つ。呼ぶ側は wintext.c と同じ問い (入れ物の大きさ 16・3・1・0・-1、空の題名、
 * 自分で答える手続き、何も書かずに 0 を返す手続き、壊したウィンドウ) を別のスレッドからする。答え、入れ物の中身 (0xEE で埋めておく)、
 * 最後のエラー、手続きに来た WM_GETTEXT・WM_GETTEXTLENGTH の wparam と InSendMessage と、手続きが動いたのが窓のスレッドか、
 * WM_GETTEXT の lparam が呼ぶ側の入れ物そのものかを書く。
 *
 * - 呼ぶ側の入れ物より大きい数を大きさに渡したとき (own.size.*)。
 * - 全体が書ける大きな入れ物と、終わりを越える大きさ (roomy.*)。
 * - 手続きが 6 文字と 0 とその先の 2 文字を書いて別の長さを答えるとき (claim): どこまで呼ぶ側の入れ物へ写るか。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int size);
IMPORT int WINAPI GetWindowTextLengthA(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI InSendMessage(void);

#define MARK 1234u
#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu

static HWND own;
static HWND liar;
static LRESULT claim;
static char *asked;
static HWND empty;
static HWND gone;
static HANDLE ready;
static DWORD owner_id;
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
        note(" sent=");
        note_hex((DWORD)InSendMessage());
        note(" owner=");
        note_hex(GetCurrentThreadId() == owner_id);
        if (msg == WM_GETTEXT) {
            note(" same=");
            note_hex((char *)lparam == asked);
        }
        if (hwnd == liar && msg == WM_GETTEXT) {
            char *out_text = (char *)lparam;
            int i;
            for (i = 0; i < 6; i++) {
                out_text[i] = (char)('P' + i);
            }
            out_text[6] = 0;
            out_text[7] = 'Y';
            out_text[8] = 'Z';
            return claim;
        }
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

static char big[0x20000];

static void put_byte(unsigned char value) {
    char digits[3];
    digits[0] = "0123456789abcdef"[value >> 4];
    digits[1] = "0123456789abcdef"[value & 15];
    digits[2] = 0;
    put(digits);
}

/* 大きさの全体が書ける大きな入れ物の末尾の `size` バイトで読む。 */
static void roomy(const char *name, HWND hwnd, int size, int past) {
    int answer;
    seen_len = 0;
    seen[0] = 0;
    asked = big + sizeof big - size;
    asked[0] = (char)0xEE;
    SetLastError(MARK);
    answer = GetWindowTextA(hwnd, asked, size + past);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" first=");
    put_byte((unsigned char)asked[0]);
    put(seen);
    put("\r\n");
}

static void text(const char *name, HWND hwnd, int size) {
    char buffer[32];
    int answer;
    int i;
    for (i = 0; i < 32; i++) {
        buffer[i] = (char)0xEE;
    }
    seen_len = 0;
    seen[0] = 0;
    SetLastError(MARK);
    asked = buffer;
    answer = GetWindowTextA(hwnd, buffer, size);
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" buffer=");
    for (i = 0; i < 24; i++) {
        put_byte((unsigned char)buffer[i]);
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

static DWORD WINAPI owner(LPVOID parameter) {
    WNDCLASSA wc;
    MSG msg;
    (void)parameter;
    owner_id = GetCurrentThreadId();
    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "othertext";
    RegisterClassA(&wc);
    own = CreateWindowExA(0, "othertext", "Hello", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    empty = CreateWindowExA(0, "othertext", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    custom = CreateWindowExA(0, "othertext", "c", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    silent = CreateWindowExA(0, "othertext", "s", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    liar = CreateWindowExA(0, "othertext", "l", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    gone = CreateWindowExA(0, "othertext", "g", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    DestroyWindow(gone);
    SetEvent(ready);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    return 0;
}

void entry(void) {
    static const LRESULT claims[] = {0, 1, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 24, 25, 26, 27, 100, 0x7FFFFFFF, (LRESULT)0x80000000u, -1};
    HANDLE thread;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, owner, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);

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
    text("own.size.0x20000", own, 0x20000);
    text("own.size.0x100000", own, 0x100000);
    text("own.size.0x10000000", own, 0x10000000);
    text("own.size.0x7fffffff", own, 0x7FFFFFFF);
    text("own.size.0x80000000", own, (int)0x80000000u);
    text("own.size.-2", own, -2);
    text("own.size.-0x10000000", own, -0x10000000);
    roomy("roomy.0x20000", own, 0x20000, 0);
    roomy("roomy.0x10000", own, 0x10000, 0);
    roomy("roomy.0x1000", own, 0x1000, 0);
    roomy("roomy.over", own, 0x1000, 0x1000000);
    for (i = 0; i < (int)(sizeof claims / sizeof claims[0]); i++) {
        claim = claims[i];
        line("claim", (DWORD)claim);
        text(" size.16", liar, 16);
        text(" size.9", liar, 9);
        text(" size.12", liar, 12);
        text(" size.24", liar, 24);
    }
    SetWindowTextA(own, "Changed title");
    text("changed", own, 16);
    text("changed.cut", own, 8);
    text_length("length.changed", own);

    PostMessageA(own, WM_QUIT, 0, 0);
    line("joined", WaitForSingleObject(thread, INFINITE));
    text("ended", own, 16);
    text_length("length.ended", own);
    put("othertext: exit\r\n");
    ExitProcess(42);
}

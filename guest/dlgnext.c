/*
 * GetNextDlgTabItem を問うゲスト。
 *
 * 隠れたモードレスのダイアログに、WS_TABSTOP の無いもの・隠れたもの・使えないもの・子のダイアログ (DS_CONTROL) の中のものを混ぜ、
 * 起点と向きを変えて答えと最後のエラーを書く。ボタンの手続きを差し替えて、呼び出しの中で届くメッセージも書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WORD;
typedef BOOL(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetNextDlgTabItem(HWND dialog, HWND control, BOOL previous);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

static HWND dialog, page;
static BOOL watching;
static void *button_proc;

static void number(DWORD value) {
    char text[12];
    int at = 11;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(text + at);
}

static void name(HWND hwnd) {
    if (hwnd == NULL) {
        put("0");
    } else if (hwnd == dialog) {
        put("dlg");
    } else if (hwnd == page) {
        put("page");
    } else {
        put("c");
        number((DWORD)GetDlgCtrlID(hwnd));
    }
}

static LRESULT CALLBACK watch(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    DWORD now = GetLastError();
    if (watching) {
        put("  to ");
        name(hwnd);
        put(" ");
        put_hex(message);
        put("\r\n");
    }
    SetLastError(now);
    return CallWindowProcA(button_proc, hwnd, message, wparam, lparam);
}

static BOOL CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)message;
    (void)wparam;
    (void)lparam;
    return 0;
}

static void ask(const char *label, HWND in, HWND from, BOOL previous) {
    HWND found;
    DWORD error;
    put(label);
    put(" ");
    name(from);
    put(previous ? " previous" : " next");
    put("\r\n");
    SetLastError(1234);
    watching = TRUE;
    found = GetNextDlgTabItem(in, from, previous);
    watching = FALSE;
    error = GetLastError();
    put(" = ");
    name(found);
    put(" e=");
    number(error);
    put("\r\n");
}

/* DS_SETFONT のテンプレート。項目は { 様式, 拡張の様式 0, x, y, cx, cy, id, 0xffff, クラス, 文字 0, 追加 0 }。 */
#define ITEM(style, y, id, class_) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, 4, y, 50, 14, id, 0xffff, class_, 'x', 0, 0
/* 様式 (下の語, 上の語), 拡張の様式, 項目の数, 矩形, メニュー, クラス, 題名, 書体 */
#define HEAD(style, count) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, count, 0, 0, 200, 120, 0, 0, 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0

_Alignas(4) static WORD outer[] = {
    HEAD(0x80c800c0u, 6),
    ITEM(0x50000000u, 4, 10, 0x82), ITEM(0x50010000u, 20, 11, 0x80), ITEM(0x40010000u, 36, 12, 0x80),
    ITEM(0x58010000u, 52, 13, 0x80), ITEM(0x50000000u, 68, 14, 0x80), ITEM(0x50010000u, 84, 15, 0x80),
};
_Alignas(4) static WORD inner[] = {
    HEAD(0x50010444u, 3),
    ITEM(0x50010000u, 4, 20, 0x80), ITEM(0x50000000u, 20, 21, 0x80), ITEM(0x50010000u, 36, 22, 0x80),
};
_Alignas(4) static WORD bare[] = {
    HEAD(0x50000444u, 2),
    ITEM(0x50000000u, 4, 40, 0x82), ITEM(0x50000000u, 20, 41, 0x80),
};

_Alignas(4) static WORD unseen[] = {
    HEAD(0x40010444u, 1),
    ITEM(0x50010000u, 4, 50, 0x80),
};

static void subclass(HWND in, int id) {
    HWND hwnd = GetDlgItem(in, id);
    button_proc = (void *)SetWindowLongA(hwnd, -4, (LONG)watch);
}

void entry(void) {
    static const int ids[] = {10, 11, 12, 13, 14, 15};
    static const int inside[] = {20, 21, 22};
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND empty;
    int i, previous;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgnext: start\r\n");
    dialog = CreateDialogIndirectParamA(instance, outer, NULL, proc, 0);
    page = CreateDialogIndirectParamA(instance, inner, dialog, proc, 0);
    put(dialog != NULL && page != NULL ? "made\r\n" : "not made\r\n");
    subclass(dialog, 11);
    subclass(dialog, 15);
    subclass(page, 20);
    subclass(page, 22);
    for (previous = 0; previous < 2; previous++) {
        ask("outer", dialog, NULL, previous);
        for (i = 0; i < 6; i++) {
            ask("outer", dialog, GetDlgItem(dialog, ids[i]), previous);
        }
        ask("outer", dialog, page, previous);
        for (i = 0; i < 3; i++) {
            ask("outer", dialog, GetDlgItem(page, inside[i]), previous);
        }
        ask("outer", dialog, dialog, previous);
        ask("page", page, NULL, previous);
        for (i = 0; i < 3; i++) {
            ask("page", page, GetDlgItem(page, inside[i]), previous);
        }
        ask("page", page, GetDlgItem(dialog, 11), previous);
    }
    empty = CreateDialogIndirectParamA(instance, bare, dialog, proc, 0);
    ask("bare", empty, NULL, 0);
    ask("bare", empty, NULL, 1);
    ask("bare", empty, GetDlgItem(empty, 41), 0);
    ask("outer", dialog, GetDlgItem(empty, 41), 0);
    ask("bare", empty, GetDlgItem(empty, 40), 0);
    ask("bare", empty, GetDlgItem(empty, 40), 1);
    ask("bare", empty, GetDlgItem(empty, 41), 1);
    {
        HWND hidden = CreateDialogIndirectParamA(instance, unseen, dialog, proc, 0);
        for (previous = 0; previous < 2; previous++) {
            ask("outer", dialog, NULL, previous);
            ask("outer", dialog, GetDlgItem(page, 22), previous);
            ask("outer", dialog, GetDlgItem(dialog, 11), previous);
            ask("outer", dialog, GetDlgItem(hidden, 50), previous);
            ask("outer", dialog, hidden, previous);
            ask("hidden", hidden, NULL, previous);
            ask("hidden", hidden, GetDlgItem(hidden, 50), previous);
        }
    }
    ask("no dialog", NULL, NULL, 0);
    ask("no control", dialog, (HWND)0x1234, 0);
    put("dlgnext: end\r\n");
    ExitProcess(42);
}

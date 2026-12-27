/*
 * DefDlgProc の DM_SETDEFID と DM_GETDEFID を問うゲスト。
 *
 * 隠れたモードレスのダイアログ (既定の押しボタンあり) と、その下の子のダイアログ (DS_CONTROL) へ DM_SETDEFID を送り、
 * ボタンに届くメッセージ、様式、DM_GETDEFID の答えを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WORD;
typedef BOOL(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);

#define DM_GETDEFID 0x400u
#define DM_SETDEFID 0x401u

static HWND dialog, page, second;
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI GetParent(HWND hwnd);
static BOOL watching;
static void *button_proc, *dialog_proc;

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
    if (hwnd == dialog) {
        put("dlg");
    } else if (hwnd == page) {
        put("page");
    } else {
        if (GetParent(hwnd) == second) {
            put("second.");
        }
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
        put(" ");
        put_hex(wparam);
        put(" ");
        put_hex((DWORD)lparam);
        put("\r\n");
    }
    SetLastError(now);
    return CallWindowProcA(button_proc, hwnd, message, wparam, lparam);
}

/* 一番外のダイアログに届く DM_GETDEFID */
static LRESULT CALLBACK root(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    DWORD now = GetLastError();
    if (watching && message == DM_GETDEFID) {
        put("  to dlg 0x00000400\r\n");
    }
    SetLastError(now);
    return CallWindowProcA(dialog_proc, hwnd, message, wparam, lparam);
}

static BOOL CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)message;
    (void)wparam;
    (void)lparam;
    return 0;
}

static void styles(void) {
    static const int out_ids[] = {11, 12, 13};
    static const int in_ids[] = {20, 21};
    int i;
    put("  styles");
    for (i = 0; i < 3; i++) {
        put(" ");
        put_hex((DWORD)GetWindowLongA(GetDlgItem(dialog, out_ids[i]), -16));
    }
    for (i = 0; i < 2; i++) {
        put(" ");
        put_hex((DWORD)GetWindowLongA(GetDlgItem(page, in_ids[i]), -16));
    }
    put("\r\n");
}

static void defid(const char *label, HWND hwnd) {
    LRESULT result = SendMessageA(hwnd, DM_GETDEFID, 0, 0);
    put("  getdefid ");
    put(label);
    put(" ");
    put_hex((DWORD)result);
    put("\r\n");
}

static void set(const char *label, HWND hwnd, int id) {
    LRESULT result;
    DWORD error;
    put(label);
    put(" set ");
    number((DWORD)id);
    put("\r\n");
    SetLastError(1234);
    watching = TRUE;
    result = SendMessageA(hwnd, DM_SETDEFID, (WPARAM)id, 0);
    watching = FALSE;
    error = GetLastError();
    put("  answered ");
    put_hex((DWORD)result);
    put(" e=");
    number(error);
    put("\r\n");
    styles();
    defid("dlg", dialog);
    defid("page", page);
}

/* 項目は { 様式, 拡張の様式 0, x, y, cx, cy, id, 0xffff, クラス, 文字, 追加 0 } の 14 語。 */
#define ITEM(style, y, id, class_) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, 4, y, 50, 14, id, 0xffff, class_, 'x', 0, 0
#define HEAD(style, count) (WORD)((style) & 0xffff), (WORD)((style) >> 16), 0, 0, count, 0, 0, 200, 120, 0, 0, 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0

_Alignas(4) static WORD outer[] = {
    HEAD(0x80c800c0u, 4),
    ITEM(0x50010001u, 4, 11, 0x80), ITEM(0x50010000u, 20, 12, 0x80), ITEM(0x50000000u, 36, 13, 0x82), ITEM(0x50010000u, 52, 14, 0x80),
};
_Alignas(4) static WORD inner[] = {
    HEAD(0x50010444u, 2),
    ITEM(0x50010000u, 4, 20, 0x80), ITEM(0x50010000u, 20, 21, 0x80),
};

/* page と同じ番号の押しボタンを持つ、二つ目の子のダイアログ */
_Alignas(4) static WORD again[] = {
    HEAD(0x50010444u, 1),
    ITEM(0x50010000u, 36, 20, 0x80),
};

static void subclass(HWND in, int id) {
    button_proc = (void *)SetWindowLongA(GetDlgItem(in, id), -4, (LONG)watch);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgdefid: start\r\n");
    dialog = CreateDialogIndirectParamA(instance, outer, NULL, proc, 0);
    page = CreateDialogIndirectParamA(instance, inner, dialog, proc, 0);
    put(dialog != NULL && page != NULL ? "made\r\n" : "not made\r\n");
    subclass(dialog, 11);
    subclass(dialog, 12);
    subclass(dialog, 14);
    subclass(page, 20);
    subclass(page, 21);
    dialog_proc = (void *)SetWindowLongA(dialog, -4, (LONG)root);
    styles();
    defid("dlg", dialog);
    defid("page", page);
    set("page", page, 20);
    set("page", page, 21);
    set("page", page, 21);
    set("page", page, 99);
    set("dlg", dialog, 12);
    set("dlg", dialog, 11);
    set("page", page, 20);
    set("dlg", dialog, 13);
    set("dlg", dialog, 20);
    set("dlg", dialog, 20);
    set("page", page, 20);
    set("page", page, 99);
    set("page", page, 99);
    second = CreateDialogIndirectParamA(instance, again, dialog, proc, 0);
    subclass(second, 20);
    set("second", second, 20);
    set("page", page, 20);
    ShowWindow(page, 0);
    set("second", second, 20);
    set("second", second, 20);
    put("dlgdefid: end\r\n");
    ExitProcess(42);
}

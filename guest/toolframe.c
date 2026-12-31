/*
 * WS_EX_TOOLWINDOW の題名の欄のあるウィンドウの枠 (user32)。Notepad++ の「Selected Tab」のドッキングする画面は、様式 0x82CD0240
 * (WS_POPUP・WS_CAPTION・WS_SYSMENU・WS_THICKFRAME・WS_MAXIMIZEBOX・DS_SETFOREGROUND・DS_SETFONT) と拡張の様式 0x80 の、隠れた
 * モードレスのダイアログを作る。
 *
 * 様式の組ごとに、AdjustWindowRectEx の答えと、隠れたウィンドウを作るときのメッセージ、様式、ウィンドウとクライアントの長方形を
 * 書く。終わりに同じ形のダイアログを DLGTEMPLATEEX から作る。DS_SETFOREGROUND (0x200) と WS_EX_TOOLWINDOW の有無を分けて、
 * 作った後の活性のウィンドウも見る。
 */
#include "out.h"
#include "user.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template, HWND owner, DLGPROC proc, LPARAM param);

static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void rect_line(const char *name, const RECT *rect) {
    put(name);
    put_value(" left", (DWORD)rect->left);
    put_value(" top", (DWORD)rect->top);
    put_value(" right", (DWORD)rect->right);
    put_value(" bottom", (DWORD)rect->bottom);
    put("\r\n");
}

static void note(UINT msg, WPARAM wparam, LPARAM lparam) {
    /* WM_GETICON・WM_GETOBJECT は他のプロセスが送るもの、登録した番号は回ごとに違う。 */
    if (!logging || msg >= 0xC000u || msg == 0x7Fu || msg == 0x3Du) {
        return;
    }
    put_value("  msg", msg);
    if (msg == 0x83u) {
        const RECT *rect = (const RECT *)lparam;
        put_value(" wparam", (DWORD)wparam);
        put_value(" left", (DWORD)rect->left);
        put_value(" top", (DWORD)rect->top);
        put_value(" right", (DWORD)rect->right);
        put_value(" bottom", (DWORD)rect->bottom);
    } else if (msg == 0x46u || msg == 0x47u) {
        /* WINDOWPOS の flags は、二つの HWND と四つの int の後。 */
        put_value(" flags", ((const DWORD *)lparam)[sizeof(HWND) / 2 + 4]);
    } else if (msg == 0x05u || msg == 0x03u) {
        put_value(" l", (DWORD)lparam);
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    note(msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    note(msg, wparam, lparam);
    /* WS_TABSTOP の子の無いダイアログの WM_INITDIALOG の wParam。 */
    if (logging && msg == 0x110u) {
        put_value("  init wparam none", wparam == 0);
        put_value(" button", (HWND)wparam == GetDlgItem(hwnd, 0x41A));
        put("\r\n");
    }
    return msg == 0x110u;
}

static void report(const char *name, HWND hwnd) {
    RECT rect;
    put(name);
    put_value(" made", hwnd != NULL);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, -16));
    put_value(" exstyle", (DWORD)GetWindowLongA(hwnd, -20));
    put("\r\n");
    GetWindowRect(hwnd, &rect);
    rect_line(" window", &rect);
    GetClientRect(hwnd, &rect);
    rect_line(" client", &rect);
}

static void shape(const char *name, DWORD style, DWORD ex_style) {
    RECT rect = {0, 0, 100, 100};
    HWND hwnd;
    put(name);
    put_value(" adjust", (DWORD)AdjustWindowRectEx(&rect, style, 0, ex_style));
    put("\r\n");
    rect_line(" adjusted", &rect);
    logging = 1;
    hwnd = CreateWindowExA(ex_style, "SakeTool", "tool", style, 50, 60, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    logging = 0;
    report(name, hwnd);
    DestroyWindow(hwnd);
}

/* DLGTEMPLATEEX (8 ポイントの MS Shell Dlg) を作る。children が 0 なら静的な欄だけ、1 なら隠れた自分で描くボタンだけ、2 なら静的な欄と
 * そのボタン、3 なら静的な欄と隠れた普通の押しボタン (どれも WS_TABSTOP は無い)。 */
static void dialog(const char *name, HWND owner, unsigned short style, unsigned short ex_style, int children) {
    static unsigned int backing[128];
    unsigned short *words = (unsigned short *)backing;
    static const char face[] = "MS Shell Dlg";
    static const char title[] = "Selected Tab";
    int at = 0, i;
    HWND hwnd;
    words[at++] = 1;
    words[at++] = 0xFFFF;
    words[at++] = 0;
    words[at++] = 0;
    words[at++] = ex_style;
    words[at++] = 0;
    words[at++] = style;
    words[at++] = 0x82CD;
    words[at++] = (unsigned short)(children >= 2 ? 2 : 1);
    words[at++] = 0;
    words[at++] = 0;
    words[at++] = 0xBA;
    words[at++] = 0x67;
    words[at++] = 0;
    words[at++] = 0;
    for (i = 0; title[i]; i++) {
        words[at++] = (unsigned short)title[i];
    }
    words[at++] = 0;
    words[at++] = 8;
    words[at++] = 0;
    words[at++] = 0x0100;
    for (i = 0; face[i]; i++) {
        words[at++] = (unsigned short)face[i];
    }
    words[at++] = 0;
    at += at & 1;
    if (children != 1) {
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0x5000;
        words[at++] = 0x10;
        words[at++] = 0x1C;
        words[at++] = 0x9C;
        words[at++] = 0x32;
        words[at++] = 0x404;
        words[at++] = 0;
        words[at++] = 0xFFFF;
        words[at++] = 0x0082;
        words[at++] = 0;
        words[at++] = 0;
        at += at & 1;
    }
    if (children != 0) {
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = (unsigned short)(children == 3 ? 0 : 0x000B);
        words[at++] = 0x4000;
        words[at++] = 0;
        words[at++] = 0;
        words[at++] = 0xBA;
        words[at++] = 0x0A;
        words[at++] = 0x41A;
        words[at++] = 0;
        words[at++] = 0xFFFF;
        words[at++] = 0x0080;
        words[at++] = 'O';
        words[at++] = 'K';
        words[at++] = 0;
        words[at++] = 0;
    }
    put(name);
    put("\r\n");
    logging = 1;
    hwnd = CreateDialogIndirectParamA(GetModuleHandleA(NULL), words, owner, dialog_proc, 0);
    logging = 0;
    report(name, hwnd);
    put_value(" active dialog", GetActiveWindow() == hwnd);
    put_value(" active owner", GetActiveWindow() == owner);
    put_value(" focus dialog", GetFocus() == hwnd);
    put_value(" focus button", children != 0 && GetFocus() == GetDlgItem(hwnd, 0x41A));
    put_value(" focus static", children != 1 && GetFocus() == GetDlgItem(hwnd, 0x404));
    put_value(" focus none", GetFocus() == NULL);
    put("\r\n");
    DestroyWindow(hwnd);
}

void entry(void) {
    WNDCLASSA class_ = {0};
    HWND owner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolframe: start\r\n");
    class_.proc = proc;
    class_.instance = GetModuleHandleA(NULL);
    class_.class_name = "SakeTool";
    line("class", (DWORD)(RegisterClassA(&class_) != 0));
    shape("tool caption", 0x80C80000u, 0x80u);
    shape("tool caption sizing", 0x80CC0000u, 0x80u);
    shape("tool docking", 0x82CD0000u, 0x80u);
    shape("tool overlapped", 0x00CF0000u, 0x80u);
    shape("tool thick", 0x80040000u, 0x80u);
    shape("plain docking", 0x82CD0000u, 0);
    owner = CreateWindowExA(0, "SakeTool", "owner", 0x00CF0000u, 100, 100, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    dialog("dialog", owner, 0x0240, 0x80, 1);
    dialog("dialog no foreground", owner, 0x0040, 0x80, 1);
    dialog("dialog plain", owner, 0x0240, 0, 1);
    dialog("dialog static first", owner, 0x0240, 0x80, 2);
    dialog("dialog static only", owner, 0x0240, 0x80, 0);
    dialog("dialog push button", owner, 0x0240, 0x80, 3);
    put("toolframe: end\r\n");
    ExitProcess(42);
}

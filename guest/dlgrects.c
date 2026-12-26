/*
 * ダイアログの矩形と枠の固定文 (SS_BLACKRECT などの塗りと枠) の、様式・大きさ・WM_GETDLGCODE の答えを問うゲスト
 * (user32 の DialogBoxIndirectParamA)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT BOOL WINAPI MapDialogRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetDlgItem(HWND dialog, int id);
IMPORT LONG WINAPI GetDialogBaseUnits(void);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_INITDIALOG 0x0110u
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define CLASS_NAME "SakeDlgRects"

static HINSTANCE instance;
static HWND owner;
static int set_font;
static __declspec(align(4)) WORD template_[256];
static int used;

static void word(WORD value) {
    template_[used++] = value;
}

static void dword(DWORD value) {
    word((WORD)value);
    word((WORD)(value >> 16));
}

static void text(const char *s) {
    for (; *s; s++) {
        word((unsigned char)*s);
    }
    word(0);
}

static void item(DWORD style, WORD id, WORD kind, short x, short y, short cx, short cy, const char *caption) {
    if (used & 1) {
        word(0);
    }
    dword(style);
    dword(0);
    word((WORD)x);
    word((WORD)y);
    word((WORD)cx);
    word((WORD)cy);
    word(id);
    word(0xffff);
    word(kind);
    text(caption);
    word(0);
}

#define ITEMS 6

/* 押しボタンと、矩形と枠の固定文 (SS_BLACKRECT・SS_GRAYRECT・SS_WHITERECT・SS_BLACKFRAME・SS_WHITEFRAME) を持つ DLGTEMPLATE。 */
static void build(DWORD style, const char *title) {
    static const WORD kinds[] = {4, 5, 6, 7, 9};
    int k;
    used = 0;
    dword(style);
    dword(0);
    word(ITEMS);
    word(10);
    word(10);
    word(120);
    word(80);
    word(0);
    word(0);
    text(title);
    item(0x50010001u, 1, 0x0080, 40, 60, 40, 14, "OK");
    for (k = 0; k < 5; k++) {
        item(0x50000000u | kinds[k], (WORD)(k + 2), 0x0082, (short)(4 + 22 * k), 4, 20, 10, "");
    }
}

static void number(const char *name, long value) {
    put(name);
    put_hex((DWORD)value);
}

static void rect(const char *name, HWND hwnd) {
    RECT window;
    GetWindowRect(hwnd, &window);
    number(name, window.left);
    number(",", window.top);
    number(",", window.right - window.left);
    number(",", window.bottom - window.top);
    number(" style=", GetWindowLongA(hwnd, -16));
    number(" ex=", GetWindowLongA(hwnd, -20));
    number(" own=", SendMessageA(hwnd, WM_GETFONT, 0, 0) != 0);
    number(" code=", SendMessageA(hwnd, 0x0087u, 0, 0));
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    RECT client, unit = {0, 0, 4, 8};
    int id;
    (void)wparam;
    (void)lparam;
    if (msg == WM_SETFONT) {
        set_font++;
        return FALSE;
    }
    if (msg != WM_INITDIALOG) {
        return FALSE;
    }
    GetClientRect(hwnd, &client);
    MapDialogRect(hwnd, &unit);
    rect("\r\ndialog=", hwnd);
    number(" client=", client.right);
    number(",", client.bottom);
    number(" unit=", unit.right);
    number(",", unit.bottom);
    number(" setfont=", set_font);
    for (id = 1; id <= ITEMS; id++) {
        number("\r\nitem=", id);
        rect(" at=", GetDlgItem(hwnd, id));
    }
    EndDialog(hwnd, 7);
    return TRUE;
}

static void run(const char *name, DWORD style, const char *title) {
    LRESULT result;
    build(style, title);
    set_font = 0;
    put(name);
    result = DialogBoxIndirectParamA(instance, template_, owner, dialog_proc, 0);
    number("\r\nresult=", result);
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = DefWindowProcA;
    wc.instance = instance;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    put("dlgrects: start\r\n");
    owner = CreateWindowExA(0, CLASS_NAME, "owner", WS_POPUP, 100, 50, 300, 200, NULL, NULL, instance, NULL);
    ShowWindow(owner, 5);
    run("thin", 0x80400000u, "");
    DestroyWindow(owner);
    number("base=", GetDialogBaseUnits());
    put("\r\ndlgrects: end\r\n");
    ExitProcess(42);
}

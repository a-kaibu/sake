/*
 * 書体の無い (DS_SETFONT の無い) テンプレートのダイアログを問うゲスト
 * (user32 の DialogBoxIndirectParamA)。
 *
 * WM_INITDIALOG で、ダイアログと子の窓の画面の長方形、クライアントの大きさ、様式、ダイアログの単位 (4, 8) の画素、
 * WM_SETFONT を受けた回数、WM_GETFONT の答えを書いて EndDialog する。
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
#define CLASS_NAME "SakeDlgNoFont"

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

#define ITEMS 4

/* 押しボタン・固定文・入力欄・チェックボックスを持つ、書体の無い DLGTEMPLATE。 */
static void build(DWORD style, const char *title) {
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
    item(0x50020000u, 2, 0x0082, 4, 4, 50, 8, "Name:");
    item(0x50810000u, 3, 0x0081, 60, 2, 50, 12, "");
    item(0x50010003u, 4, 0x0080, 60, 20, 50, 10, "&Check");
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
    put("dlgnofont: start\r\n");
    owner = CreateWindowExA(0, CLASS_NAME, "owner", WS_POPUP, 100, 50, 300, 200, NULL, NULL, instance, NULL);
    ShowWindow(owner, 5);
    run("thin", 0x80400000u, "");
    run("caption", 0x80c00000u, "Caption");
    run("modal frame", 0x80c800c0u - 0x40u, "Frame");
    DestroyWindow(owner);
    number("base=", GetDialogBaseUnits());
    put("\r\ndlgnofont: end\r\n");
    ExitProcess(42);
}

/*
 * 持ち主のある DS_CENTER の無いダイアログの置き場と、DS_SETFONT の無い雛形・"MS Sans Serif" と "Helv" の書体を問うゲスト
 * (user32 の DialogBoxIndirectParamA)。
 *
 * WM_INITDIALOG で、ダイアログの窓の画面の長方形、持ち主のクライアントの左上、クライアントの大きさ、ダイアログの単位 (4, 8) の
 * 画素、WM_GETFONT の書体を書いて EndDialog する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;
typedef struct { long height, width, escapement, orientation, weight; unsigned char italic, underline, strikeout, charset, out_precision, clip_precision, quality, pitch; char face[32]; } LOGFONT_;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT BOOL WINAPI MapDialogRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_INITDIALOG 0x0110u
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define CLASS_NAME "SakeDlgPlace"

static HINSTANCE instance;
static HWND owner;
static int set_font;
static WORD template_[128];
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

/* 項目の無い DLGTEMPLATE。face が NULL なら DS_SETFONT の無い雛形。 */
static void build(DWORD style, short x, short y, const char *face) {
    used = 0;
    dword(face ? style | 0x40u : style & ~0x40u);
    dword(0);
    word(0);
    word((WORD)x);
    word((WORD)y);
    word(120);
    word(80);
    word(0);
    word(0);
    text("Owned");
    if (face) {
        word(8);
        text(face);
    }
}

static void number(const char *name, long value) {
    put(name);
    put_hex((DWORD)value);
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    RECT window, client, unit = {0, 0, 4, 8};
    POINT corner = {0, 0};
    LOGFONT_ font;
    HANDLE handle;
    int i;
    (void)wparam;
    (void)lparam;
    if (msg == WM_SETFONT) {
        set_font++;
        return FALSE;
    }
    if (msg != WM_INITDIALOG) {
        return FALSE;
    }
    GetWindowRect(hwnd, &window);
    GetClientRect(hwnd, &client);
    MapDialogRect(hwnd, &unit);
    if (owner) {
        ClientToScreen(owner, &corner);
    }
    number(" at=", window.left);
    number(",", window.top);
    number(" size=", window.right - window.left);
    number(",", window.bottom - window.top);
    number(" client=", client.right);
    number(",", client.bottom);
    number(" origin=", corner.x);
    number(",", corner.y);
    number(" unit=", unit.right);
    number(",", unit.bottom);
    number(" style=", GetWindowLongA(hwnd, -16));
    number(" ex=", GetWindowLongA(hwnd, -20));
    number(" setfont=", set_font);
    handle = (HANDLE)SendMessageA(hwnd, WM_GETFONT, 0, 0);
    number(" own=", handle != NULL);
    if (handle) {
        for (i = 0; i < (int)sizeof font; i++) {
            ((char *)&font)[i] = 0;
        }
        GetObjectA(handle, sizeof font, &font);
        number(" height=", font.height);
        number(" weight=", font.weight);
        number(" charset=", font.charset);
        put(" face=");
        put(font.face);
    }
    EndDialog(hwnd, 7);
    return TRUE;
}

static void run(const char *name, DWORD style, short x, short y, const char *face) {
    LRESULT result;
    build(style, x, y, face);
    set_font = 0;
    put(name);
    result = DialogBoxIndirectParamA(instance, template_, owner, dialog_proc, 0);
    number(" result=", result);
    put("\r\n");
}

static void placed(const char *name, DWORD style, int x, int y, int hidden) {
    static const short places[][2] = {{0, 0}, {20, 20}, {-10, -10}, {300, 40}, {1000, 0}, {0, 1000}, {-500, -500}};
    int i;
    owner = CreateWindowExA(0, CLASS_NAME, "owner", style, x, y, 300, 200, NULL, NULL, instance, NULL);
    if (!hidden) {
        ShowWindow(owner, 5);
    }
    put(name);
    put("\r\n");
    for (i = 0; i < (int)(sizeof places / sizeof places[0]); i++) {
        number("x=", places[i][0]);
        number(" y=", places[i][1]);
        run("", 0x80c800c0u, places[i][0], places[i][1], "MS Shell Dlg");
    }
    DestroyWindow(owner);
}

void entry(void) {
    static WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = DefWindowProcA;
    wc.instance = instance;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    put("dlgplace: start\r\n");
    number("screen=", GetSystemMetrics(0));
    number(",", GetSystemMetrics(1));
    put("\r\n");
    placed("popup", WS_POPUP, 100, 50, 0);
    placed("overlapped", 0x00cf0000u, 100, 50, 0);
    placed("right bottom", WS_POPUP, 800, 600, 0);
    placed("left top", WS_POPUP, -100, -50, 0);
    placed("hidden", WS_POPUP, 100, 50, 1);
    owner = CreateWindowExA(0, CLASS_NAME, "owner", WS_POPUP, 100, 50, 300, 200, NULL, NULL, instance, NULL);
    ShowWindow(owner, 5);
    run("abs align", 0x80c800c1u, 20, 20, "MS Shell Dlg");
    run("no modal frame", 0x80c80000u, 20, 20, "MS Shell Dlg");
    run("system font", 0x80c800c0u, 20, 20, NULL);
    run("system font caption", 0x80c00000u, 20, 20, NULL);
    run("system font thin", 0x80400000u, 20, 20, NULL);
    run("system font centred", 0x80c808c0u, 20, 20, NULL);
    run("MS Sans Serif", 0x90c800c0u, 20, 20, "MS Sans Serif");
    run("Helv", 0x90c800c0u, 20, 20, "Helv");
    DestroyWindow(owner);
    owner = NULL;
    run("ownerless negative", 0x80c800c0u, -50, -50, "MS Shell Dlg");
    run("ownerless far", 0x80c800c0u, 1000, 1000, "MS Shell Dlg");
    run("ownerless system font", 0x80c800c0u, 20, 20, NULL);
    put("dlgplace: end\r\n");
    ExitProcess(42);
}

/*
 * プロパティシートの本体の枠 (持ち主の無いモーダルの、DS_CONTEXTHELP と DS_MODALFRAME を持つ "MS Shell Dlg" 8 のダイアログ) を問うゲスト。
 *
 * comctl32 がシートに使うのと同じ様式 (0x90c820c4)・位置・大きさ・書体の DLGTEMPLATE を作り、DialogBoxIndirectParamA で開く。
 * WM_INITDIALOG で、様式・拡張の様式・窓とクライアントの画面の長方形・ダイアログの単位の換算・書体・子の部品の位置を書き、
 * EndDialog する。見えるウィンドウには他のプロセスが題名を読みに来るので、最後のエラーは書かない (guest/winlog.h)。
 */
#include "winlog.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
typedef unsigned short WORD;

IMPORT LRESULT WINAPI DialogBoxIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT BOOL WINAPI MapDialogRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u
#define WM_INITDIALOG 0x0110u
#define WM_CTLCOLORDLG 0x0136u
#define WM_CTLCOLORBTN 0x0135u
#define SM_CXSCREEN 0
#define SM_CYSCREEN 1

typedef struct { long height, width, escapement, orientation, weight; unsigned char italic, underline, strikeout, charset, out_precision, clip_precision, quality, pitch; char face[32]; } LOGFONT_;

/* DLGTEMPLATE (旧い形)。WORD の列で作る。 */
static WORD template_[256];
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

static void item(DWORD style, short x, int id, const char *name) {
    if (used & 1) {
        word(0);
    }
    dword(style);
    dword(0);
    word((WORD)x);
    word(122);
    word(50);
    word(14);
    word((WORD)id);
    word(0xffff);
    word(0x0080);
    text(name);
    word(0);
}

static void build(void) {
    dword(0x90c820c4u);
    dword(0);
    word(2);
    word(20);
    word(20);
    word(220);
    word(140);
    word(0);
    word(0);
    text("Sheet");
    word(8);
    text("MS Shell Dlg");
    item(0x50030001u, 4, 1, "OK");
    item(0x50030000u, 166, 9, "Help");
}

static void rects(const char *name, HWND hwnd) {
    RECT r;
    put(name);
    GetWindowRect(hwnd, &r);
    put_rect(" window", &r);
    GetClientRect(hwnd, &r);
    put_rect(" client", &r);
    put("\r\n");
}

static void describe(HWND hwnd) {
    RECT unit = {4, 8, 220, 140};
    LOGFONT_ font;
    int i;
    put_value("style", (DWORD)GetWindowLongA(hwnd, -16));
    put_value(" ex", (DWORD)GetWindowLongA(hwnd, -20));
    put("\r\n");
    rects("dialog", hwnd);
    rects("ok", GetDlgItem(hwnd, 1));
    rects("help", GetDlgItem(hwnd, 9));
    MapDialogRect(hwnd, &unit);
    put_rect("mapped", &unit);
    put("\r\n");
    for (i = 0; i < (int)sizeof font; i++) {
        ((char *)&font)[i] = 0;
    }
    GetObjectA((HANDLE)SendMessageA(hwnd, WM_GETFONT, 0, 0), sizeof font, &font);
    put_value("font.height", (DWORD)font.height);
    put_value(" weight", (DWORD)font.weight);
    put_value(" charset", font.charset);
    put(" face=");
    put(font.face);
    put("\r\n");
    put_value("screen.x", (DWORD)GetSystemMetrics(SM_CXSCREEN));
    put_value(" y", (DWORD)GetSystemMetrics(SM_CYSCREEN));
    put("\r\n");
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_INITDIALOG) {
        watch(0, hwnd, "dialog");
        describe(hwnd);
        EndDialog(hwnd, 7);
        return TRUE;
    }
    if (msg == WM_SETFONT || msg == WM_CTLCOLORDLG || msg == WM_CTLCOLORBTN) {
        put_value("proc msg", msg);
        put_value(" handle", wparam != 0);
        put("\r\n");
        return FALSE;
    }
    if (!unlogged(msg, lparam)) {
        put_value("proc msg", msg);
        put_value(" wparam", msg == 0x0087u ? 0 : (wparam > 0xffff ? 1 : (DWORD)wparam));
        put("\r\n");
    }
    return FALSE;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    on_screen = 1;
    watched_by_others = 1;
    put("dlghelp: start\r\n");
    build();
    line("result", (DWORD)DialogBoxIndirectParamA(GetModuleHandleA(NULL), template_, NULL, dialog_proc, 0));
    put("dlghelp: end\r\n");
    ExitProcess(42);
}

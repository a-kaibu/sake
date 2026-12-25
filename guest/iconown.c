/*
 * ウィンドウの大きいアイコンに置くハンドルの種類を決める縦断シナリオ (user32 の CreateIcon・DestroyIcon と、WM_SETICON・WM_GETICON の
 * 既定の処理)。体験版 c02c の Inno Setup の子 trial.tmp (Delphi の TMainForm) は、LoadIconA で資源から読んだアイコンを大きいアイコンに置く。
 *
 * 台本ごとに新しい隠れたウィンドウを作り、一文字ずつ行う: 大きいアイコンを、B は 32x32 と 16x16 の像のある資源の組 BOTH、L は 32x32 の像
 * だけの組 LONE、A・Q・E・I は標準の IDI_APPLICATION・IDI_QUESTION・IDI_EXCLAMATION・IDI_INFORMATION、C と D は CreateIcon で
 * 作った 32x32 と 16x16、X は壊したアイコン、J はハンドルでない値にする。b は小さいアイコンを BOTH に、n は大きいアイコンを無しにする。
 * d は D のアイコンを DestroyIcon で壊す。g は WM_GETICON の三つの答え、f は枠を作り直す SetWindowPos。
 */
#include "out.h"
#include "gdi.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *mask, const BYTE *color);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define MARK 1234u
#define WM_GETICON 0x007Fu
#define WM_SETICON 0x0080u

static const char NAMES[] = "BLAQEICDXJ";
static HICON icons[10];
static BOOL watch;
static BYTE mask[128];
static BYTE color[128];
static HINSTANCE module;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_icon(const char *name, DWORD value) {
    char text[2];
    int i;
    text[0] = value == 0 ? '0' : '?';
    text[1] = 0;
    for (i = 0; i < 10; i++) {
        if (value != 0 && value == (DWORD)icons[i]) {
            text[0] = NAMES[i];
        }
    }
    put(name);
    put("=");
    put(text);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (watch && msg == WM_GETICON && lparam == 0) {
        put_value(" (", wparam);
        put(")");
        put_icon("", (DWORD)result);
    }
    return result;
}

static HICON create(const char *name, int width, int height, const BYTE *and_mask, const BYTE *colors) {
    HICON icon;
    SetLastError(MARK);
    icon = CreateIcon(module, width, height, 1, 1, and_mask, colors);
    put(name);
    put_value(" made", icon != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return icon;
}

static void destroy(const char *name, HICON icon) {
    BOOL done;
    SetLastError(MARK);
    done = DestroyIcon(icon);
    put(name);
    put_value(" result", (DWORD)done);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void play(const char *script) {
    HWND window;
    int i;
    put("script ");
    put(script);
    put("\r\n");
    icons[7] = CreateIcon(module, 16, 16, 1, 1, mask, color);
    window = CreateWindowExA(0, "Plain", "MainForm", 0x06CF0000u, 1, 95, 320, 240, NULL, NULL, module, NULL);
    for (i = 0; script[i] != 0; i++) {
        char name[4];
        DWORD got = 0;
        DWORD error;
        int kind;
        name[0] = ' ';
        name[1] = script[i];
        name[2] = 0;
        put(name);
        SetLastError(MARK);
        if (script[i] == 'g') {
            for (kind = 0; kind < 3; kind++) {
                SetLastError(MARK);
                got = (DWORD)DefWindowProcA(window, WM_GETICON, (WPARAM)kind, 0);
                error = GetLastError();
                put_icon(" icon", got);
                put_value(" error", error);
            }
        } else if (script[i] == 'f') {
            watch = TRUE;
            got = (DWORD)SetWindowPos(window, NULL, 0, 0, 0, 0, 0x37u);
            error = GetLastError();
            watch = FALSE;
            put_value(" result", got);
            put_value(" error", error);
        } else if (script[i] == 'd') {
            got = (DWORD)DestroyIcon(icons[7]);
            error = GetLastError();
            put_value(" result", got);
            put_value(" error", error);
        } else {
            DWORD icon = 0;
            for (kind = 0; NAMES[kind] != 0; kind++) {
                if (NAMES[kind] == script[i]) {
                    icon = (DWORD)icons[kind];
                }
            }
            if (script[i] == 'b') {
                icon = (DWORD)icons[0];
            }
            SetLastError(MARK);
            got = (DWORD)DefWindowProcA(window, WM_SETICON, script[i] == 'b' ? 0 : 1, (LPARAM)icon);
            error = GetLastError();
            put_icon(" result", got);
            put_value(" error", error);
        }
        put("\r\n");
    }
    DestroyWindow(window);
}

void entry(void) {
    static const char *const SCRIPTS[] = {
        "f", "Bg", "Bgfgfg", "fBgf", "Lg", "Lgfgfg", "BLgf", "LBgf", "BAgf", "ABgf", "BCgf", "CBgf", "BBgf", "Bngf",
        "Qg", "Eg", "Ig", "Cg", "Dg", "CDg", "DCg", "bg", "bBgf", "Bbgf", "bLgf",
        "Ddg", "Ddgf", "Ddn", "DdBg", "dDg", "dDgf", "Xg", "Xgf", "BXgf", "Jg", "Jgf", "BJgf", "XBg", "JBg",
    };
    WNDCLASSA wc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconown: start\r\n");
    module = GetModuleHandleA(NULL);
    for (i = 0; i < sizeof(color); i++) {
        color[i] = (BYTE)(i * 3u);
    }
    icons[6] = create("create.32", 32, 32, mask, color);
    icons[8] = create("create.16", 16, 16, mask, color);
    create("create.zero.width", 0, 16, mask, color);
    create("create.zero.height", 16, 0, mask, color);
    create("create.negative", -16, 16, mask, color);
    destroy("destroy.16", icons[8]);
    destroy("destroy.16.again", icons[8]);
    destroy("destroy.junk", (HICON)0x1234);
    icons[0] = LoadIconA(module, "BOTH");
    icons[1] = LoadIconA(module, "LONE");
    icons[2] = LoadIconA(NULL, (LPCSTR)32512);
    icons[3] = LoadIconA(NULL, (LPCSTR)32514);
    icons[4] = LoadIconA(NULL, (LPCSTR)32515);
    icons[5] = LoadIconA(NULL, (LPCSTR)32516);
    icons[9] = (HICON)0x1234;
    wc.style = 8;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "Plain";
    line("class", RegisterClassA(&wc) != 0);
    for (i = 0; i < sizeof(SCRIPTS) / sizeof(SCRIPTS[0]); i++) {
        play(SCRIPTS[i]);
    }
    destroy("destroy.32", icons[6]);
    put("iconown: end\r\n");
    ExitProcess(42);
}

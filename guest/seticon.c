/*
 * ウィンドウのアイコンの覚えの一生を決める縦断シナリオ (user32 の WM_SETICON・WM_GETICON の既定の処理と、枠の変化がアイコンを
 * 尋ねる WM_GETICON)。体験版 c02c の Inno Setup の子 trial.tmp (Delphi の TMainForm) は、隠れたウィンドウに大きいアイコンだけを置いてから大きさを
 * 変え、枠を変える間の WM_WINDOWPOSCHANGED の中から SetScrollInfo を呼ぶ。
 *
 * 台本ごとに新しい隠れたウィンドウを作り、一文字ずつ行う: A と H は大きいアイコンを標準の二つ (IDI_APPLICATION・IDI_HAND) に、C は
 * 自分で作った大きいアイコンに、a は大きいアイコンを無しに、S と T は小さいアイコンを標準の二つ (IDI_QUESTION・IDI_EXCLAMATION) に、s は無しに
 * する。m は大きさを変える SetWindowPos、f は枠を作り直す SetWindowPos、x は f の WM_WINDOWPOSCHANGED の中で縦の SetScrollInfo
 * (0..0)、v は縦の SetScrollInfo (0..0)、g は WM_GETICON の三つの答え。答えのハンドルはどの文字で置いたかで書く (無しは 0、
 * 置いていないハンドルは ?)。台本の組は、アイコンの無いクラスと、IDI_INFORMATION のアイコンのあるクラスの両方で行う。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HICON WINAPI CreateIcon(HINSTANCE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *mask, const BYTE *color);
IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define MARK 1234u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_GETICON 0x007Fu
#define WM_SETICON 0x0080u

static const char NAMES[] = "AHCST";
static HICON icons[5];
static BOOL watch;
static BOOL nested;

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
    for (i = 0; i < 5; i++) {
        if (value == (DWORD)icons[i]) {
            text[0] = NAMES[i];
        }
    }
    put(name);
    put("=");
    put(text);
}

static DWORD range(HWND window) {
    SCROLLINFO info;
    info.size = sizeof(info);
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = 0;
    info.page = 0x131u;
    return (DWORD)SetScrollInfo(window, 1, &info, TRUE);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    BOOL shown = watch && msg < 0xC000u && msg != 0x003Du && msg != 0x031Fu && !(msg == WM_GETICON && lparam != 0);
    if (shown) {
        put(" ");
        put_hex(msg);
        if (msg == WM_GETICON) {
            put_value("(", wparam);
            put_value(" error", GetLastError());
            put(")");
        }
    }
    if (nested && msg == WM_WINDOWPOSCHANGED) {
        nested = FALSE;
        put(" [");
        put_value("range", range(hwnd));
        put_value(" error", GetLastError());
        put("]");
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    if (shown && msg == WM_GETICON) {
        put_icon("", (DWORD)result);
    }
    return result;
}

static void play(HINSTANCE module, const char *class_name, const char *script) {
    HWND window;
    int cx = 320;
    int i;
    put("script ");
    put(class_name);
    put(" ");
    put(script);
    put("\r\n");
    window = CreateWindowExA(0, class_name, "MainForm", 0x06CF0000u, 1, 95, cx, 240, NULL, NULL, module, NULL);
    for (i = 0; script[i] != 0; i++) {
        char name[4];
        DWORD got = 0;
        DWORD error;
        BOOL handle = FALSE;
        name[0] = ' ';
        name[1] = script[i];
        name[2] = 0;
        put(name);
        if (script[i] == 'g') {
            int kind;
            for (kind = 0; kind < 3; kind++) {
                SetLastError(MARK);
                got = (DWORD)DefWindowProcA(window, WM_GETICON, (WPARAM)kind, 0);
                error = GetLastError();
                put_icon(" icon", got);
                put_value(" error", error);
            }
            put("\r\n");
            continue;
        }
        watch = TRUE;
        SetLastError(MARK);
        switch (script[i]) {
        case 'A':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 1, (LPARAM)icons[0]);
            handle = TRUE;
            break;
        case 'H':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 1, (LPARAM)icons[1]);
            handle = TRUE;
            break;
        case 'C':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 1, (LPARAM)icons[2]);
            handle = TRUE;
            break;
        case 'a':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 1, 0);
            handle = TRUE;
            break;
        case 'S':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 0, (LPARAM)icons[3]);
            handle = TRUE;
            break;
        case 'T':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 0, (LPARAM)icons[4]);
            handle = TRUE;
            break;
        case 's':
            got = (DWORD)DefWindowProcA(window, WM_SETICON, 0, 0);
            handle = TRUE;
            break;
        case 'm':
            cx += 16;
            got = (DWORD)SetWindowPos(window, NULL, 1, 95, cx, 240, 0x14u);
            break;
        case 'x':
            nested = TRUE;
            got = (DWORD)SetWindowPos(window, NULL, 0, 0, 0, 0, 0x37u);
            break;
        case 'f':
            got = (DWORD)SetWindowPos(window, NULL, 0, 0, 0, 0, 0x37u);
            break;
        case 'v':
            got = range(window);
            break;
        }
        error = GetLastError();
        watch = FALSE;
        if (handle) {
            put_icon(" result", got);
        } else {
            put_value(" result", got);
        }
        put_value(" error", error);
        put("\r\n");
    }
    DestroyWindow(window);
}

void entry(void) {
    static const char *const SCRIPTS[] = {
        "f", "x", "xf", "m", "v", "vx", "gfg",
        "Ag", "Agfgfg", "fAgfgf", "Cg", "Cgfgf", "fCgfgf", "Hgf", "AHgfgf", "AAgf", "ACgf", "CAgf", "Aagfgf", "aAgf", "ag", "agf", "faf", "Aaagf", "AaAgf", "fAafgf",
        "Sg", "Sgfgf", "fSgfgf", "STgfgf", "Ssgfgf", "sSgf", "sgf", "fsf",
        "SAgfgf", "ASgfgf", "ASsgfgf", "ASagfgf", "ASasgf", "fASfgf", "fSAfgf", "ASHgf", "SAsgf",
        "vAmmg", "vAvmm", "Ammg", "Amvm", "vCmm", "vSmm", "Axf", "fAxf", "vAxf",
    };
    static BYTE mask[128];
    static BYTE color[128];
    HINSTANCE module;
    WNDCLASSA wc;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("seticon: start\r\n");
    module = GetModuleHandleA(NULL);
    for (i = 0; i < sizeof(color); i++) {
        color[i] = (BYTE)(i * 3u);
    }
    icons[0] = LoadIconA(NULL, (LPCSTR)32512);
    icons[1] = LoadIconA(NULL, (LPCSTR)32513);
    icons[2] = CreateIcon(module, 32, 32, 1, 1, mask, color);
    icons[3] = LoadIconA(NULL, (LPCSTR)32514);
    icons[4] = LoadIconA(NULL, (LPCSTR)32515);
    wc.style = 8;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "Plain";
    line("class.plain", RegisterClassA(&wc) != 0);
    wc.icon = LoadIconA(NULL, (LPCSTR)32516);
    wc.class_name = "Iconic";
    line("class.iconic", RegisterClassA(&wc) != 0);
    for (i = 0; i < sizeof(SCRIPTS) / sizeof(SCRIPTS[0]); i++) {
        play(module, "Plain", SCRIPTS[i]);
    }
    for (i = 0; i < sizeof(SCRIPTS) / sizeof(SCRIPTS[0]); i++) {
        play(module, "Iconic", SCRIPTS[i]);
    }
    put("seticon: end\r\n");
    ExitProcess(42);
}

/*
 * 隠れたメニューつきのウィンドウを 800x600 の全画面のポップアップにする縦断シナリオ (user32)。体験版 4025deebff58 (看護戦隊
 * ナースレンジャー) は、SetWindowPos(HWND_NOTOPMOST、旗 0) で活性にした隠れたウィンドウ (使えない入力欄の子がある) を、
 * ChangeDisplaySettingsA(DEVMODEA {dmSize 0x9C、dmFields DM_PELSWIDTH | DM_PELSHEIGHT、800x600}, CDS_FULLSCREEN) の後に
 * SetWindowLongA(GWL_STYLE) で枠の無い 0x86000000 にし、SetWindowPos(HWND_TOPMOST、0,0,806,606、旗 0) で動かし、SetMenu(NULL) で
 * メニューを外し、ShowWindow(SW_HIDE) の後で見せる。同じ順に呼ぶ。
 *
 * 手続きへ来るメッセージ (guest/showlog.h) と、それぞれの答えと最後のエラー (前に 1234 にする)、後のウィンドウとクライアントの
 * 長方形・様式・拡張様式・カーソルの位置を書く。終わりに ChangeDisplaySettingsA(NULL, 0) で画面を戻す。
 *
 * 画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#include "out.h"
#include "user.h"
#define SHOWLOG_IME_VARIES
#define SHOWLOG_POS_FLAGS
#define SHOWLOG_MOUSE_VARIES
#include "showlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT LONG WINAPI ChangeDisplaySettingsA(void *mode, DWORD flags);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);

#define WS_TRIAL 0x82CB0000u
#define WS_FULL 0x86000000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define HWND_TOPMOST ((HWND)-1)
#define HWND_NOTOPMOST ((HWND)-2)
#define CDS_FULLSCREEN 4u
#define SW_HIDE 0
#define SW_SHOW 5
#define BLACK_BRUSH 4

static HWND window;

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
}

static void done(const char *name, DWORD result) {
    DWORD error = GetLastError();
    RECT got;
    POINT cursor;
    depth--;
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    GetCursorPos(&cursor);
    put_value(" cursor", (DWORD)cursor.x);
    put(",");
    put_hex((DWORD)cursor.y);
    put("\r\n");
}

static void pump(void) {
    MSG msg;
    int i;
    /* 取り出す間に最後のエラーが変わるかは問わない。 */
    SetLastError(0);
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_COMPOSED && msg.hwnd == window && !MOUSE_VARIES(msg.message)) {
            put_value("peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND edit;
    unsigned char mode[0x9C];
    unsigned int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fullpop: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 4;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeFullPop";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    window = CreateWindowExA(0, "SakeFullPop", "SakeFullPop", WS_TRIAL, 0, 0, 320, 258, NULL, LoadMenuA(module, "SAKEFULLPOP"), module, NULL);
    call("place");
    done("place", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 104, 54, 816, 659, 0));
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, module, NULL);
    ShowWindow(edit, SW_HIDE);
    EnableWindow(edit, FALSE);

    for (i = 0; i < sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    *(DWORD *)(mode + 40) = 0x00180000u;
    *(DWORD *)(mode + 108) = 800;
    *(DWORD *)(mode + 112) = 600;
    call("display");
    done("display", (DWORD)ChangeDisplaySettingsA(mode, CDS_FULLSCREEN));
    call("style");
    done("style", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)WS_FULL));
    call("topmost");
    done("topmost", (DWORD)SetWindowPos(window, HWND_TOPMOST, 0, 0, 806, 606, 0));
    call("menu");
    done("menu", (DWORD)SetMenu(window, NULL));
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
    pump();
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    call("update");
    done("update", (DWORD)UpdateWindow(window));
    call("focus");
    done("focus", (DWORD)(SetFocus(window) == window));
    pump();
    call("restore");
    done("restore", (DWORD)ChangeDisplaySettingsA(NULL, 0));
    pump();
    put("fullpop: end\r\n");
    ExitProcess(42);
}

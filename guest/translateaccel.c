/*
 * TranslateAcceleratorA の縦断シナリオ (user32)。NScripter の体験版はメッセージの繰り返しで全てのメッセージを
 * TranslateAcceleratorA(ウィンドウ, 表, &msg) に通す。
 *
 * 資源 (guest/translateaccel.rc) の表を LoadAcceleratorsA で読み、メニューの無い隠れたウィンドウ (`plain`) とメニューの
 * あるウィンドウ (`menu`) へ、作った MSG を渡す。各呼び出しの前に最後のエラーを 1234 にし、答えと最後のエラーと、呼び出しの
 * 間にウィンドウの手続きが受けた全てのメッセージ (`  got`。メニューの知らせのメニューは menu・sub0・sub1 の名前) を書く:
 * - WM_TIMER、WM_KEYDOWN の F5 (表の 101)・F6 (103、メニューに無い)・'A' (仮想キーの表に無い)、WM_CHAR の 'a' (102)、
 *   WM_SYSKEYDOWN の Enter (Alt を押していない Alt+Enter)、WM_KEYUP の F5、WM_KEYDOWN の F7 (2 つ目の popup)・F8 (最上段)・
 *   F9 (灰色)・F10 (Shift の行)・F11 (Ctrl の行)・F12 (popup の中の popup)、WM_SYSKEYDOWN の F5。
 * - 表が NULL・表でない値、ウィンドウが NULL、MSG のウィンドウが渡したウィンドウと違う場合。
 * - 送られたメッセージ (WM_COMMAND・WM_INITMENU・WM_INITMENUPOPUP・WM_UNINITMENUPOPUP) の DefWindowProcA の答え。
 * 受けたメッセージには受けたウィンドウ (`to=plain`・`to=menu`) を書く (MSG のウィンドウでなく渡したウィンドウが受ける)。
 *
 * 引数の一文字の手順は sake の試験だけが使う (実機の出力として比べない): `g` は灰色の項目の GetMenuState、`d` は灰色の
 * 最上段の項目を持つメニューの行を描かせ、`s` は Shift を押した後の TranslateAcceleratorA を行う。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadAcceleratorsA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI TranslateAcceleratorA(HWND hwnd, HANDLE table, MSG *msg);
IMPORT HANDLE WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetMenu(HWND hwnd);
IMPORT HANDLE WINAPI GetSubMenu(HANDLE menu, int position);
IMPORT UINT WINAPI GetMenuState(HANDLE menu, UINT item, UINT flags);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HANDLE menu);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT short WINAPI GetKeyState(int key);
IMPORT int WINAPI lstrlenA(const char *text);
IMPORT void WINAPI Sleep(DWORD millis);

#define MARK 1234u
#define WM_TIMER 0x0113u
#define WM_KEYDOWN 0x0100u
#define WM_KEYUP 0x0101u
#define WM_CHAR 0x0102u
#define WM_SYSKEYDOWN 0x0104u

static int recording;
static HWND plain_window;
static HWND menu_window;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (recording) {
        HANDLE bar = GetMenu(hwnd);
        put("  got to=");
        put(hwnd == plain_window ? "plain" : hwnd == menu_window ? "menu" : "other");
        put(" msg=");
        put_hex(msg);
        put(" w=");
        if (msg == 0x0116u || msg == 0x0117u || msg == 0x0125u) {
            /* メニューのハンドルは実機と互換層で値が違うので、名前で書く。 */
            if ((HANDLE)wparam == bar) {
                put("menu");
            } else if ((HANDLE)wparam == GetSubMenu(bar, 0)) {
                put("sub0");
            } else if ((HANDLE)wparam == GetSubMenu(bar, 1)) {
                put("sub1");
            } else {
                put_hex((DWORD)wparam);
            }
        } else {
            put_hex((DWORD)wparam);
        }
        put(" l=");
        put_hex((DWORD)lparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void translate(const char *name, HWND hwnd, HANDLE table, HWND target, UINT message, WPARAM wparam, LPARAM lparam) {
    MSG msg;
    int result;
    DWORD error;
    msg.hwnd = target;
    msg.message = message;
    msg.wparam = wparam;
    msg.lparam = lparam;
    msg.time = 0;
    msg.pt.x = 0;
    msg.pt.y = 0;
    put(name);
    put("\r\n");
    recording = 1;
    SetLastError(MARK);
    result = TranslateAcceleratorA(hwnd, table, &msg);
    error = GetLastError();
    recording = 0;
    put("  ret=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void cases(const char *kind, HWND hwnd, HANDLE table) {
    char name[64];
    int i;
    static const char *names[] = {"timer", "f5", "f6", "keya", "chara", "sysenter", "f5up", "f7", "f8", "f9", "f10", "f11", "f12", "sysf5"};
    static const UINT messages[] = {WM_TIMER, WM_KEYDOWN, WM_KEYDOWN, WM_KEYDOWN, WM_CHAR, WM_SYSKEYDOWN, WM_KEYUP, WM_KEYDOWN, WM_KEYDOWN, WM_KEYDOWN, WM_KEYDOWN, WM_KEYDOWN, WM_KEYDOWN, WM_SYSKEYDOWN};
    static const WPARAM wparams[] = {1, 0x74, 0x75, 0x41, 'a', 0x0D, 0x74, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x7B, 0x74};
    static const LPARAM lparams[] = {0, 0x003F0001, 0x00400001, 0x001E0001, 0x001E0001, 0x201C0001, (LPARAM)0xC03F0001u, 0x00410001, 0x00420001, 0x00430001, 0x00440001, 0x00570001, 0x00580001, 0x203F0001};
    for (i = 0; i < 14; i++) {
        int at = 0;
        const char *part = kind;
        while (*part) {
            name[at++] = *part++;
        }
        name[at++] = '.';
        part = names[i];
        while (*part) {
            name[at++] = *part++;
        }
        name[at] = 0;
        translate(name, hwnd, table, hwnd, messages[i], wparams[i], lparams[i]);
    }
}

/* sake の試験だけが使う手順。どれも sake では対応範囲の外として止まるので、戻れば 43 で終わる。 */
static void local(char mode, HINSTANCE instance, HWND plain, HWND menu, HANDLE table) {
    MSG msg;
    if (mode == 'g') {
        GetMenuState(GetMenu(menu), 106, 0);
    } else if (mode == 'd') {
        SetMenu(plain, LoadMenuA(instance, "GRAYBAR"));
        ShowWindow(plain, 10);
        DrawMenuBar(plain);
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            DispatchMessageA(&msg);
        }
    } else if (mode == 's') {
        ShowWindow(menu, 10);
        while (GetKeyState(0x10) >= 0) {
            PeekMessageA(&msg, NULL, 0, 0, 1);
            Sleep(1);
        }
        translate("shift.f5", plain, table, plain, WM_KEYDOWN, 0x74, 0x003F0001);
    }
    ExitProcess(43);
}

void entry(void) {
    const char *command = GetCommandLineA();
    int n = lstrlenA(command);
    char mode = n >= 2 && command[n - 2] == ' ' ? command[n - 1] : 0;
    WNDCLASSA wc;
    HINSTANCE instance;
    HANDLE table;
    HWND plain;
    HWND menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeAccel";
    line("class.ok", RegisterClassA(&wc) != 0);
    table = LoadAcceleratorsA(instance, "SAKETA");
    line("table.ok", table != NULL);
    plain = CreateWindowExA(0, "SakeAccel", "plain", 0x00CA0000u, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    line("plain.ok", plain != NULL);
    menu = CreateWindowExA(0, "SakeAccel", "menu", 0x00CA0000u, 0, 0, 320, 240, NULL, LoadMenuA(instance, "SAKEMENU"), instance, NULL);
    line("menu.ok", menu != NULL);
    plain_window = plain;
    menu_window = menu;
    if (mode != 0) {
        local(mode, instance, plain, menu, table);
    }
    cases("plain", plain, table);
    cases("menu", menu, table);
    translate("nulltable.timer", plain, NULL, plain, WM_TIMER, 1, 0);
    translate("nulltable.f5", plain, NULL, plain, WM_KEYDOWN, 0x74, 0x003F0001);
    translate("badtable.timer", plain, (HANDLE)0x1234, plain, WM_TIMER, 1, 0);
    translate("badtable.f5", plain, (HANDLE)0x1234, plain, WM_KEYDOWN, 0x74, 0x003F0001);
    translate("nullwindow.timer", NULL, table, plain, WM_TIMER, 1, 0);
    translate("nullwindow.f5", NULL, table, plain, WM_KEYDOWN, 0x74, 0x003F0001);
    translate("other.f5", plain, table, menu, WM_KEYDOWN, 0x74, 0x003F0001);
    recording = 1;
    put("defproc\r\n");
    line("defproc.command", (DWORD)DefWindowProcA(menu, 0x0111u, 0x00010065u, 0));
    line("defproc.initmenu", (DWORD)DefWindowProcA(menu, 0x0116u, (WPARAM)GetMenu(menu), 0));
    line("defproc.initmenupopup", (DWORD)DefWindowProcA(menu, 0x0117u, (WPARAM)GetSubMenu(GetMenu(menu), 0), 0));
    line("defproc.uninitmenupopup", (DWORD)DefWindowProcA(menu, 0x0125u, (WPARAM)GetSubMenu(GetMenu(menu), 0), 0));
    recording = 0;
    line("destroy.menu", (DWORD)DestroyWindow(menu));
    line("destroy.plain", (DWORD)DestroyWindow(plain));
    put("translateaccel: exit\r\n");
    ExitProcess(42);
}

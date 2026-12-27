/*
 * MDI の無いウィンドウでの DefFrameProc (MDI クライアントが NULL) と DefMDIChildProc (user32)。
 *
 * 同じ形のウィンドウを手続きの終わりの関数だけ変えて作り、作る・見せる・題名・焦点・大きさ・命令・閉じるで届くメッセージと、
 * 既定の関数の答えを読む。DefWindowProc の場合と比べる。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT LRESULT WINAPI DefFrameProcA(HWND hwnd, HWND client, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefMDIChildProcA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int room);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI IsWindow(HWND hwnd);
IMPORT LRESULT WINAPI DefFrameProcW(HWND hwnd, HWND client, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefMDIChildProcW(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetWindowTextW(HWND hwnd, unsigned short *text, int room);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *title, DWORD style, int x, int y, int width, int height, HWND parent, void *menu, HINSTANCE instance, void *param);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra, window_extra;
    HINSTANCE instance;
    void *icon, *cursor, *background;
    const unsigned short *menu_name;
    const unsigned short *class_name;
} WNDCLASSW;
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wc);

static int flavor;
static int recording;

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    LRESULT result = flavor == 0 ? DefWindowProcA(hwnd, message, wparam, lparam)
        : flavor == 1 ? DefFrameProcA(hwnd, NULL, message, wparam, lparam)
                      : DefMDIChildProcA(hwnd, message, wparam, lparam);
    /* 後から届くシェルのメッセージと、時刻やカーソルで変わるものは数えない。 */
    /* 入力の状態の窓の知らせ (WM_IME_*) は環境で変わる。 */
    if (recording && message != 0x20 && message != 0x7F && message != 0x84 && message != 0x200 && message != 0x281 && message != 0x282 && message < 0xC000u) {
        line("  msg", message);
        /* 番地とハンドルを返すメッセージは、0 かどうかだけを読む。 */
        line("   result", message == 0x14 || message == 0x81 || message == 0x1 || message == 0x83 ? (DWORD)result : (DWORD)(result != 0));
    }
    return result;
}

static void pump(void) {
    MSG m;
    while (PeekMessageA(&m, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&m);
    }
}

static void one(int which) {
    HWND hwnd;
    char text[16];
    int length;
    flavor = which;
    recording = 1;
    take_last_input();
    line("flavor", (DWORD)which);
    hwnd = CreateWindowExA(0, "mdiproc", "first", 0x00CF0000u, 10, 10, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line(" made", (DWORD)(hwnd != NULL));
    ShowWindow(hwnd, 5);
    pump();
    line(" set", (DWORD)SetWindowTextA(hwnd, "second"));
    length = GetWindowTextA(hwnd, text, 16);
    line(" length", (DWORD)length);
    SetFocus(hwnd);
    line(" focus", (DWORD)(GetFocus() == hwnd));
    line(" command", (DWORD)SendMessageA(hwnd, 0x0111, 1, 0));
    line(" menuchar", (DWORD)SendMessageA(hwnd, 0x0120, 'x', 0));
    line(" nextmenu", (DWORD)SendMessageA(hwnd, 0x0213, 0x25, 0));
    line(" size", (DWORD)SendMessageA(hwnd, 0x0005, 0, 100 | (50 << 16)));
    line(" user", (DWORD)SendMessageA(hwnd, 0x0400, 1, 2));
    /* 閉じて壊すときの活性の移りは、手続きでなくウィンドウの並びで決まる。 */
    recording = 0;
    line(" close", (DWORD)SendMessageA(hwnd, 0x0010, 0, 0));
    line(" alive", (DWORD)IsWindow(hwnd));
    pump();
}

/* W の版は、手続きが DefWindowProcW のウィンドウに題名の設定と読みを直に呼ぶ。 */
static void wide(void) {
    HWND hwnd;
    unsigned short text[16];
    WNDCLASSW wc = {0};
    wc.proc = DefWindowProcW;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = L"mdiprocw";
    RegisterClassW(&wc);
    take_last_input();
    hwnd = CreateWindowExW(0, L"mdiprocw", L"first", 0x00CF0000u, 10, 10, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("wide.made", (DWORD)(hwnd != NULL));
    line(" frame.set", (DWORD)DefFrameProcW(hwnd, NULL, 0x000C, 0, (LPARAM)(UINT_PTR)L"frame"));
    line(" frame.length", (DWORD)GetWindowTextW(hwnd, text, 16));
    line(" child.set", (DWORD)DefMDIChildProcW(hwnd, 0x000C, 0, (LPARAM)(UINT_PTR)L"child!!"));
    line(" child.length", (DWORD)DefMDIChildProcW(hwnd, 0x000E, 0, 0));
    line(" first", (DWORD)(GetWindowTextW(hwnd, text, 16) != 0 ? text[0] : 0));
}

void entry(void) {
    WNDCLASSA wc = {0};
    int which;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mdiproc: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "mdiproc";
    RegisterClassA(&wc);
    for (which = 0; which < 3; which++) {
        one(which);
    }
    wide();
    put("mdiproc: end\r\n");
    ExitProcess(42);
}

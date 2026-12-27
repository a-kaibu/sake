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

static int flavor;

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    LRESULT result = flavor == 0 ? DefWindowProcA(hwnd, message, wparam, lparam)
        : flavor == 1 ? DefFrameProcA(hwnd, NULL, message, wparam, lparam)
                      : DefMDIChildProcA(hwnd, message, wparam, lparam);
    /* 後から届くシェルのメッセージと、時刻やカーソルで変わるものは数えない。 */
    if (message != 0x20 && message != 0x7F && message != 0x84 && message != 0x200 && message < 0xC000u) {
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
    line(" close", (DWORD)SendMessageA(hwnd, 0x0010, 0, 0));
    line(" alive", (DWORD)IsWindow(hwnd));
    pump();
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
    put("mdiproc: end\r\n");
    ExitProcess(42);
}

/*
 * ウィンドウの手続きの中でのファイバーの切り替え (kernel32 の SwitchToFiber と user32 の SendMessageA) の縦断シナリオ。
 *
 * - 手続きの中で別のファイバーへ切り替え、そこから同じウィンドウへ送り、戻って手続きを終える (入れ子の順)。
 * - 二つのファイバーがどちらも手続きの途中で眠り、先に始めた送りが先に終わる (入れ子でない順)。それぞれの SendMessageA が
 *   自分の手続きの答えを受け取るか。
 */
#include "out.h"
#include "user.h"

typedef void(WINAPI *FIBER_START)(LPVOID parameter);

IMPORT LPVOID WINAPI ConvertThreadToFiber(LPVOID parameter);
IMPORT LPVOID WINAPI CreateFiber(DWORD stack, FIBER_START start, LPVOID parameter);
IMPORT void WINAPI DeleteFiber(LPVOID fiber);
IMPORT void WINAPI SwitchToFiber(LPVOID fiber);

#define WM_APP 0x8000u

static LPVOID home;
static LPVOID other;
static HWND window;

static void step(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

/* lparam が 0 でなければ、そのファイバーへ切り替えてから答える。 */
static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP) {
        step("proc.enter", (DWORD)wparam);
        if (lparam) {
            SwitchToFiber((LPVOID)lparam);
        }
        step("proc.leave", (DWORD)wparam);
        return (LRESULT)(wparam + 0x100u);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void WINAPI sends(LPVOID parameter) {
    (void)parameter;
    step("nested.other", (DWORD)SendMessageA(window, WM_APP, 2, 0));
    SwitchToFiber(home);
    step("crossed.other", (DWORD)SendMessageA(window, WM_APP, 4, (LPARAM)home));
    SwitchToFiber(home);
}

void entry(void) {
    WNDCLASSA cls = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fiberproc: start\r\n");
    cls.proc = proc;
    cls.instance = GetModuleHandleA(NULL);
    cls.class_name = "sake.fiberproc";
    RegisterClassA(&cls);
    window = CreateWindowExA(0, "sake.fiberproc", "", 0, 0, 0, 100, 100, NULL, NULL, cls.instance, NULL);
    step("window", window != NULL);
    home = ConvertThreadToFiber(NULL);
    other = CreateFiber(0, sends, NULL);
    step("nested.home", (DWORD)SendMessageA(window, WM_APP, 1, (LPARAM)other));
    step("crossed.home", (DWORD)SendMessageA(window, WM_APP, 3, (LPARAM)other));
    SwitchToFiber(other);
    DeleteFiber(other);
    DestroyWindow(window);
    put("fiberproc: end\r\n");
    ExitProcess(42);
}

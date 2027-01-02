/*
 * 性能の契約のウィンドウ手続きのゲスト (wndprocloop): frames.txt の回数だけ、自分のウィンドウへ送る・投稿して配る・描き直す。
 * 1 回あたりの確保の回数を、回数の違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "out.h"
#include "user.h"

IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *cls);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, LPCSTR cls, LPCSTR name, DWORD style, int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI DefWindowProcA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PeekMessageA(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT LRESULT WINAPI DispatchMessageA(const MSG *msg);

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

static DWORD seen;

static LRESULT CALLBACK proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message >= 0x400) {
        seen++;
        return 0;
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

void entry(void) {
    DWORD i, count = frames();
    static WNDCLASSA cls;
    HWND window;
    MSG msg;
    cls.proc = proc;
    cls.class_name = "loop";
    RegisterClassA(&cls);
    window = CreateWindowExA(0, "loop", "loop", 0, 0, 0, 64, 64, NULL, NULL, NULL, NULL);
    if (window == NULL) {
        ExitProcess(2);
    }
    for (i = 0; i < count; i++) {
        SendMessageA(window, 0x400, i, 0);
        PostMessageA(window, 0x401, i, 0);
        while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
            TranslateMessage(&msg);
            DispatchMessageA(&msg);
        }
    }
    ExitProcess(seen == count * 2 ? 42 : 3);
}

/*
 * LockWindowUpdate のシナリオ: 戻り値と最後のエラー (二つ目の窓、解除、無い窓)、固定した窓と子の DC の描ける所と
 * 描いた画素、固定の間の無効な範囲、解いた後の無効な範囲と WM_PAINT を書く。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

typedef void *HRGN;
IMPORT BOOL WINAPI LockWindowUpdate(HWND hwnd);
IMPORT HDC WINAPI GetDCEx(HWND hwnd, HRGN region, DWORD flags);
IMPORT int WINAPI GetClipBox(HDC dc, RECT *rect);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int width, int height, DWORD rop);
IMPORT COLORREF WINAPI GetPixel(HDC dc, int x, int y);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI ValidateRect(HWND hwnd, const RECT *rect);
IMPORT int WINAPI GetSystemMetrics(int index);

static int paints;

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x000F) {
        paints++;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void clip(const char *name, HDC dc) {
    RECT box;
    put(name);
    put(": ");
    line("kind", (DWORD)GetClipBox(dc, &box));
    line("right", (DWORD)box.right);
    line("bottom", (DWORD)box.bottom);
}

static void update(const char *name, HWND window) {
    RECT box;
    put(name);
    put(": ");
    line("pending", (DWORD)GetUpdateRect(window, &box, 0));
    line("left", (DWORD)box.left);
    line("top", (DWORD)box.top);
    line("right", (DWORD)box.right);
    line("bottom", (DWORD)box.bottom);
}

static void call(const char *name, HWND window) {
    SetLastError(1234);
    put(name);
    put(": ");
    line("answer", (DWORD)LockWindowUpdate(window));
    line("error", GetLastError());
}

void entry(void) {
    WNDCLASSA class;
    HWND top, other, child;
    HDC dc, before;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    class.style = 0;
    class.proc = proc;
    class.class_extra = 0;
    class.window_extra = 0;
    class.instance = GetModuleHandleA(NULL);
    class.icon = NULL;
    class.cursor = NULL;
    class.background = NULL;
    class.menu_name = NULL;
    class.class_name = "SakeLock";
    RegisterClassA(&class);
    top = CreateWindowExA(0, "SakeLock", "lock", 0x00CF0000, 40, 50, 320, 200, NULL, NULL, class.instance, NULL);
    other = CreateWindowExA(0, "SakeLock", "other", 0x00CF0000, 400, 50, 200, 150, NULL, NULL, class.instance, NULL);
    child = CreateWindowExA(0, "SakeLock", "child", 0x50000000, 20, 30, 80, 50, top, (HMENU)1, class.instance, NULL);
    ShowWindow(top, 5);
    ShowWindow(other, 5);
    UpdateWindow(top);
    UpdateWindow(other);
    ValidateRect(child, NULL);
    before = GetDCEx(top, NULL, 2);
    call("lock", top);
    call("lock.again", top);
    call("lock.other", other);
    call("lock.stray", (HWND)0x7fff1234);
    clip("held.clip", before);
    ReleaseDC(top, before);
    dc = GetDCEx(top, NULL, 2);
    clip("locked.clip", dc);
    line("locked.patblt", (DWORD)PatBlt(dc, 5, 5, 10, 10, 0x00000042));
    line("locked.pixel", GetPixel(dc, 7, 7));
    ReleaseDC(top, dc);
    dc = GetDCEx(top, NULL, 0x402);
    clip("locked.flag.clip", dc);
    line("locked.flag.patblt", (DWORD)PatBlt(dc, 5, 5, 10, 10, 0x00000042));
    line("locked.flag.pixel", GetPixel(dc, 7, 7));
    ReleaseDC(top, dc);
    dc = GetDCEx(child, NULL, 2);
    clip("locked.child.clip", dc);
    ReleaseDC(child, dc);
    dc = GetDCEx(other, NULL, 2);
    clip("locked.other.clip", dc);
    ReleaseDC(other, dc);
    update("locked.update", top);
    paints = 0;
    UpdateWindow(top);
    line("locked.paints", (DWORD)paints);
    call("unlock", NULL);
    call("unlock.again", NULL);
    update("unlocked.update", top);
    update("unlocked.other", other);
    update("unlocked.child", child);
    dc = GetDCEx(top, NULL, 2);
    clip("unlocked.clip", dc);
    line("unlocked.pixel", GetPixel(dc, 7, 7));
    ReleaseDC(top, dc);
    call("lock.silent", top);
    call("unlock.silent", NULL);
    update("silent.update", top);
    call("lock.destroyed", other);
    DestroyWindow(other);
    call("lock.after.destroy", top);
    call("unlock.last", NULL);
    ExitProcess(42);
}

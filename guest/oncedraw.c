/*
 * プロセスで最初の GetSystemMetrics の準備 (重なるウィンドウとポップアップの CreateWindowExA・AdjustWindowRect(Ex) が
 * 共にし、最後のエラーを 0 にする) を、他の縦断シナリオがウィンドウより前に呼ぶ GetDC・ReleaseDC・FillRect・
 * LoadCursorA・EnumDisplayMonitors・SetCursorPos が済ませないかの縦断シナリオ (user32)。
 *
 * それぞれ最後のエラーを 1234 にして呼び、後の最後のエラーを書く (FillRect は 4x4 のビットマップを選んだメモリの DC に白いブラシで)。次に
 * AdjustWindowRect (準備がまだなら最後のエラーが 0 になる) と、NScripter の様式の重なるウィンドウを作り、各メッセージの
 * 最後のエラーを書く。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HANDLE WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

typedef void *HMONITOR;
typedef BOOL(CALLBACK *MONITORENUMPROC)(HMONITOR, HDC, RECT *, LPARAM);
IMPORT BOOL WINAPI EnumDisplayMonitors(HDC dc, const RECT *clip, MONITORENUMPROC proc, LPARAM data);

static BOOL CALLBACK each(HMONITOR monitor, HDC dc, RECT *rect, LPARAM data) {
    (void)monitor;
    (void)dc;
    (void)rect;
    (void)data;
    return TRUE;
}

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    put_value(" left", GetLastError());
    put("\r\n");
    return result;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    RECT rect;
    HDC screen;
    HDC memory;
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncedraw: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    screen = GetDC(NULL);
    put_value("pre.getdc", screen != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.releasedc", (DWORD)ReleaseDC(NULL, screen));
    put_value(" error", GetLastError());
    put("\r\n");
    memory = CreateCompatibleDC(NULL);
    bitmap = CreateCompatibleBitmap(memory, 4, 4);
    SelectObject(memory, bitmap);
    rect.left = 0;
    rect.top = 0;
    rect.right = 4;
    rect.bottom = 4;
    SetLastError(MARK);
    put_value("pre.fill", (DWORD)FillRect(memory, &rect, (HBRUSH)GetStockObject(0)));
    put_value(" error", GetLastError());
    put("\r\n");
    DeleteDC(memory);
    DeleteObject(bitmap);
    SetLastError(MARK);
    put_value("pre.cursor.load", LoadCursorA(NULL, (LPCSTR)32512) != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.monitors", (DWORD)EnumDisplayMonitors(NULL, NULL, each, 0));
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("pre.cursor", (DWORD)SetCursorPos(10, 10));
    put_value(" error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("pre.adjust", (DWORD)AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE));
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOnce";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeOnce", "once", WS_NSCRIPTER, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncedraw: end\r\n");
    ExitProcess(42);
}

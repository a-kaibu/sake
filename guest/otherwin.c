/*
 * 別のスレッドのウィンドウを動かす・名前を替える・前面にする縦断シナリオ (user32 の SetWindowPos・SetForegroundWindow・
 * SetWindowTextA・GetDC・ReleaseDC)。体験版 a3fd の主スレッドは、窓のスレッドが作った隠れたウィンドウ (style 0x04CA0000、
 * ex 0x00040100) に SetWindowPos(窓, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW)、
 * SetForegroundWindow、SetWindowTextA、GetDC を呼ぶ。
 *
 * 窓のスレッドは GetMessageA で待ち、手続きへ来たメッセージを書く。呼ぶ側は呼び出しの前と後に行を書くので、呼び出しが
 * 手続きの済むのを待つかも分かる。IME と、ほかのプロセスが窓を見るためのメッセージは書かない。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT BOOL WINAPI InSendMessage(void);

#define MARK 1234u
#define HWND_NOTOPMOST ((HWND)(DWORD)0xFFFFFFFEu)

static HWND window;
static HANDLE ready;
static HANDLE calm;

static BOOL noise(UINT msg) {
    return msg == 0x7F || msg == 0x3D || msg == 0xD || msg == 0xE || msg == 0x31F || (msg >= 0x281 && msg <= 0x291) || msg >= 0xC000;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (noise(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("  msg ");
    put_hex(msg);
    put(" sent=");
    put_hex((DWORD)InSendMessage());
    if (msg == 0x86 || msg == 0x6 || msg == 0x18 || msg == 0x5 || msg == 0x3 || msg == 0x1C) {
        put(" wparam=");
        put_hex(wparam & 0xFFFFu);
    }
    if (msg == 0x46 || msg == 0x47) {
        put(" flags=");
        put_hex(((const DWORD *)lparam)[6]);
    }
    put("\r\n");
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put("  end ");
    put_hex(msg);
    put(" result=");
    put_hex((DWORD)result);
    put("\r\n");
    return result;
}

static DWORD WINAPI owner(LPVOID parameter) {
    WNDCLASSA wc;
    MSG msg;
    (void)parameter;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeOtherWin";
    RegisterClassA(&wc);
    window = CreateWindowExA(0x40100u, "SakeOtherWin", "other", 0x04CA0000u, 112, 84, 816, 639, NULL, NULL, wc.instance, NULL);
    SetEvent(ready);
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        if (msg.message == WM_APP) {
            SetEvent(calm);
            continue;
        }
        DispatchMessageA(&msg);
    }
    return 0;
}

/* 窓のスレッドが、置かれたメッセージまで済ませるのを待つ。 */
static void settle(void) {
    PostMessageA(window, WM_APP, 0, 0);
    WaitForSingleObject(calm, INFINITE);
}

static void begin(const char *name) {
    put(name);
    put(": begin\r\n");
    SetLastError(MARK);
}

static void end(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    settle();
}

void entry(void) {
    HANDLE thread;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    calm = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, owner, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    settle();
    line("visible.before", (DWORD)IsWindowVisible(window));
    begin("title");
    end("title", (DWORD)SetWindowTextA(window, "renamed"));
    begin("show");
    end("show", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, 0x43));
    line("visible.after", (DWORD)IsWindowVisible(window));
    line("foreground.after_show", GetForegroundWindow() == window);
    begin("foreground");
    end("foreground", (DWORD)SetForegroundWindow(window));
    line("foreground.after", GetForegroundWindow() == window);
    begin("show.again");
    end("show.again", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, 0x43));
    begin("getdc");
    dc = GetDC(window);
    end("getdc", dc != NULL);
    begin("releasedc");
    end("releasedc", (DWORD)ReleaseDC(window, dc));
    begin("title.visible");
    end("title.visible", (DWORD)SetWindowTextA(window, "again"));
    PostMessageA(window, WM_CLOSE, 0, 0);
    settle();
    line("window.after_close", (DWORD)IsWindow(window));
    (void)thread;
    put("otherwin: exit\r\n");
    ExitProcess(42);
}

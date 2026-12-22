/*
 * 別のスレッドのウィンドウを動かす・名前を替える・前面にする縦断シナリオ (user32 の SetWindowPos・SetForegroundWindow・
 * SetWindowTextA・GetDC・ReleaseDC)。体験版 a3fd の主スレッドは、窓のスレッドが作った隠れたウィンドウ (style 0x04CA0000、
 * ex 0x00040100) に SetWindowPos(窓, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW)、
 * SetForegroundWindow、SetWindowTextA、GetDC を呼ぶ。
 *
 * 窓のスレッドは GetMessageA で待ち、手続きへ来たメッセージを自分のバッファへ書く。呼ぶ側は答えを書いた後で、窓のスレッドが
 * 置かれたメッセージまで済ませるのを待ってから、そのバッファを書き出す。二つのスレッドの行は混ざらず、手続きの済むのを待つ
 * 呼び出しか (sent=1) は InSendMessage で分かる。IME と、ほかのプロセスが窓を見るためのメッセージは書かない。WM_PAINT は、
 * 置かれたメッセージが尽きてから届くので、呼ぶ側の次の送信と前後する。それも書かない。マウスのメッセージは、
 * 前面になった窓の上にポインタがあるときだけ来るので書かない。
 *
 * SetForegroundWindow は待たずに返り、断られたとき (前面の権利の無い CI の実機) は活性化のメッセージが後から届く。呼ぶ側は
 * 窓のスレッドが活性化 (WM_ACTIVATE) を済ませるのを待ってから先へ進む。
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
static HANDLE active;
static char heard[4096];
static DWORD heard_len;

static BOOL noise(UINT msg) {
    return msg == 0xF || msg == 0x20 || msg == 0x84 || msg == 0xA0 || msg == 0x2A2 || msg == 0x2A3 || (msg >= 0x200 && msg <= 0x20E) || msg == 0x7F || msg == 0x3D || msg == 0xD || msg == 0xE || msg == 0x31F || (msg >= 0x281 && msg <= 0x291) || msg >= 0xC000;
}

static void note(const char *text) {
    while (*text && heard_len + 1 < sizeof heard) {
        heard[heard_len++] = *text++;
    }
    heard[heard_len] = 0;
}

static void note_hex(DWORD value) {
    char digits[11];
    int i;
    digits[0] = '0';
    digits[1] = 'x';
    for (i = 0; i < 8; i++) {
        digits[2 + i] = "0123456789abcdef"[(value >> (28 - i * 4)) & 15];
    }
    digits[10] = 0;
    note(digits);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (noise(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    note("  msg ");
    note_hex(msg);
    note(" sent=");
    note_hex((DWORD)InSendMessage());
    if (msg == 0x86 || msg == 0x6 || msg == 0x18 || msg == 0x5 || msg == 0x3 || msg == 0x1C) {
        note(" wparam=");
        note_hex(wparam & 0xFFFFu);
    }
    if (msg == 0x46 || msg == 0x47) {
        note(" flags=");
        note_hex(((const DWORD *)lparam)[6]);
    }
    note("\r\n");
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    note("  end ");
    note_hex(msg);
    note(" result=");
    note_hex((DWORD)result);
    note("\r\n");
    if (msg == 0x6 && (wparam & 0xFFFFu) != 0) {
        SetEvent(active);
    }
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
        if (!IsWindow(window)) {
            SetEvent(calm);
        }
    }
    return 0;
}

/* 窓のスレッドが済むのを待ち、その間に手続きへ来たメッセージを書き出す。 */
static void hear(void) {
    WaitForSingleObject(calm, INFINITE);
    put(heard);
    heard_len = 0;
    heard[0] = 0;
}

/* 窓のスレッドが、置かれたメッセージまで済ませるのを待つ。 */
static void settle(void) {
    PostMessageA(window, WM_APP, 0, 0);
    hear();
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
    BOOL foreground;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    calm = CreateEventA(NULL, FALSE, FALSE, NULL);
    active = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, owner, NULL, 0, NULL);
    WaitForSingleObject(ready, INFINITE);
    settle();
    line("visible.before", (DWORD)IsWindowVisible(window));
    SetLastError(MARK);
    end("title", (DWORD)SetWindowTextA(window, "renamed"));
    SetLastError(MARK);
    end("show", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, 0x43));
    line("visible.after", (DWORD)IsWindowVisible(window));
    line("foreground.after_show", GetForegroundWindow() == window);
    SetLastError(MARK);
    foreground = SetForegroundWindow(window);
    error = GetLastError();
    WaitForSingleObject(active, 10000);
    SetLastError(error);
    end("foreground", (DWORD)foreground);
    line("foreground.after", GetForegroundWindow() == window);
    SetLastError(MARK);
    end("show.again", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, 0x43));
    SetLastError(MARK);
    dc = GetDC(window);
    end("getdc", dc != NULL);
    SetLastError(MARK);
    end("releasedc", (DWORD)ReleaseDC(window, dc));
    SetLastError(MARK);
    end("title.visible", (DWORD)SetWindowTextA(window, "again"));
    PostMessageA(window, WM_CLOSE, 0, 0);
    hear();
    line("window.after_close", (DWORD)IsWindow(window));
    (void)thread;
    put("otherwin: exit\r\n");
    ExitProcess(42);
}

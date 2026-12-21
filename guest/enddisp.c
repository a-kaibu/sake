/*
 * WM_PAINT の手続きが描き直しを済ませずに戻ったときの、DispatchMessageA の後の消去 (user32)。体験版 0b71 は、描く面がまだ
 * 無い間の WM_PAINT で、hdc が 0 の PAINTSTRUCT で EndPaint だけを呼ぶ。
 *
 * 見えるポップアップの全体を無効にし、PeekMessageA (WM_PAINT だけ) と DispatchMessageA を三度まで繰り返して、取り出せたか、
 * DispatchMessageA の値、送られた WM_PAINT と WM_ERASEBKGND の数、送られた順 (P と E) を書く。手続きの答え:
 *
 * - nothing: 何もせずに 0 を返す
 * - seven: 何もせずに 7 を返す
 * - paint: BeginPaint と EndPaint
 *
 * 消去の引数が偽の場合、WM_ERASEBKGND が 0 を返した後の BeginPaint の fErase、UpdateWindow でも同じ場合を書く。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

enum { NOTHING, SEVEN, PAINT };

static int mode;
static DWORD paints;
static DWORD erases;
static DWORD unerased;
static LRESULT erase_answer = 1;
static char order[16];
static DWORD orders;

static void note(char mark) {
    if (orders < sizeof order - 1) {
        order[orders++] = mark;
        order[orders] = 0;
    }
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_ERASEBKGND) {
        note('E');
        erases++;
        return erase_answer;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        note('P');
        paints++;
        switch (mode) {
        case NOTHING:
            return 0;
        case SEVEN:
            return 7;
        default:
            BeginPaint(hwnd, &paint);
            unerased = (DWORD)paint.erase;
            EndPaint(hwnd, &paint);
            return 0;
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void row(const char *label, DWORD got, DWORD result) {
    put(label);
    field(" got=", got);
    field(" result=", result);
    field(" paints=", paints);
    field(" erases=", erases);
    field(" unerased=", unerased);
    put(" order=");
    put(order);
    put("\r\n");
    paints = erases = unerased = orders = 0;
    order[0] = 0;
}

static void dispatch(const char *label) {
    MSG msg;
    DWORD result = 0;
    BOOL got = PeekMessageA(&msg, NULL, WM_PAINT, WM_PAINT, PM_REMOVE);
    if (got) {
        result = (DWORD)DispatchMessageA(&msg);
    }
    row(label, (DWORD)got, result);
}

static void run(const char *label, HWND window, int how, BOOL erase, int update) {
    int i;
    put(label);
    put("\r\n");
    mode = how;
    InvalidateRect(window, NULL, erase);
    for (i = 0; i < 3; i++) {
        if (update) {
            row("  update", 1, (DWORD)UpdateWindow(window));
        } else {
            dispatch("  dispatch");
        }
    }
    mode = PAINT;
    dispatch("  rest");
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeEndDisp";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeEndDisp", "enddisp", WS_POPUP, 10, 10, 40, 30, NULL, NULL, wc.instance, NULL);
    mode = PAINT;
    ShowWindow(window, SW_SHOWNORMAL);
    UpdateWindow(window);
    paints = erases = unerased = orders = 0;
    order[0] = 0;
    run("nothing", window, NOTHING, TRUE, 0);
    run("nothing_keep", window, NOTHING, FALSE, 0);
    run("seven", window, SEVEN, TRUE, 0);
    run("paint", window, PAINT, TRUE, 0);
    run("update_nothing", window, NOTHING, TRUE, 1);
    erase_answer = 0;
    run("refused", window, NOTHING, TRUE, 0);
    run("update_refused", window, NOTHING, TRUE, 1);
    DestroyWindow(window);
    ExitProcess(42);
}

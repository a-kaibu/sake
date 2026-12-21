/*
 * BeginPaint を呼ばずに EndPaint を呼ぶ縦断シナリオ (user32 の EndPaint)。椎名里緒 (体験版 0b71) は、描く面がまだ無い間の
 * WM_PAINT で、BeginPaint を呼ばずに hdc が 0 の PAINTSTRUCT で EndPaint を呼ぶ。
 *
 * 見えるポップアップの全体を消去つきで無効にして UpdateWindow で WM_PAINT を送らせ、手続きが次のように答えたときの
 * EndPaint の戻り値と最後のエラー、送られた WM_PAINT と WM_ERASEBKGND の数を書く。続けてもう一度 UpdateWindow を呼び、
 * 更新の領域が残っているか (また WM_PAINT が来るか) を書く:
 *
 * - normal: BeginPaint と EndPaint
 * - zero: hdc が 0 の PAINTSTRUCT で EndPaint だけ
 * - zero_default: 同じことをしてから DefWindowProcA へ渡す
 * - twice: BeginPaint・EndPaint の後に、同じ PAINTSTRUCT でもう一度 EndPaint
 * - got: GetDC の DC を hdc に入れた PAINTSTRUCT で EndPaint だけ。その DC をその後 ReleaseDC する
 *
 * 終わりに、描いていないとき (outside) の答えを書く。各 EndPaint の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "input.h"
#include "paint.h"

#define MARK 1234u

enum { NORMAL, ZERO, ZERO_DEFAULT, TWICE, GOT };

static int mode;
static DWORD paints;
static DWORD erases;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void end(const char *label, HWND hwnd, const PAINTSTRUCT *paint) {
    BOOL result;
    DWORD error;
    SetLastError(MARK);
    result = EndPaint(hwnd, paint);
    error = GetLastError();
    put(label);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
}

static void zero(PAINTSTRUCT *paint) {
    DWORD i;
    for (i = 0; i < sizeof *paint; i++) {
        ((volatile unsigned char *)paint)[i] = 0;
    }
}

static LRESULT WINAPI proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_ERASEBKGND) {
        erases++;
        return 1;
    }
    if (msg == WM_PAINT) {
        PAINTSTRUCT paint;
        paints++;
        zero(&paint);
        switch (mode) {
        case NORMAL:
            BeginPaint(hwnd, &paint);
            end("  end", hwnd, &paint);
            return 0;
        case TWICE:
            BeginPaint(hwnd, &paint);
            end("  end", hwnd, &paint);
            end("  end.again", hwnd, &paint);
            return 0;
        case GOT:
            paint.hdc = GetDC(hwnd);
            end("  end", hwnd, &paint);
            SetLastError(MARK);
            line("  release", (DWORD)ReleaseDC(hwnd, paint.hdc));
            line("  release.error", GetLastError());
            return 0;
        default:
            end("  end", hwnd, &paint);
            if (mode == ZERO) {
                return 0;
            }
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void counts(const char *label) {
    put(label);
    put_value(" paints", paints);
    put_value(" erases", erases);
    put("\r\n");
    paints = 0;
    erases = 0;
}

static void run(const char *label, HWND window, int how) {
    put(label);
    put("\r\n");
    mode = how;
    InvalidateRect(window, NULL, TRUE);
    UpdateWindow(window);
    counts("  first");
    UpdateWindow(window);
    counts("  second");
    /* 残った領域を空にする。 */
    mode = NORMAL;
    UpdateWindow(window);
    counts("  rest");
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    PAINTSTRUCT paint;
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
    wc.class_name = "SakeEndStray";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeEndStray", "endstray", WS_POPUP, 10, 10, 40, 30, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    mode = NORMAL;
    put("show\r\n");
    ShowWindow(window, SW_SHOWNORMAL);
    UpdateWindow(window);
    paints = 0;
    erases = 0;
    run("normal", window, NORMAL);
    run("zero", window, ZERO);
    run("zero_default", window, ZERO_DEFAULT);
    run("twice", window, TWICE);
    run("got", window, GOT);
    zero(&paint);
    end("outside", window, &paint);
    line("destroy", (DWORD)DestroyWindow(window));
    ExitProcess(42);
}

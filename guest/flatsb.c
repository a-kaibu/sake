/*
 * 平らなスクロールバー (comctl32 の InitializeFlatSB・FlatSB_SetScrollProp・FlatSB_SetScrollInfo)。体験版 b502b06fe9f1 (QLIE、
 * Delphi の Forms の TScrollingWinControl) と同じ順に、隠れたフォームへ呼ぶ: WM_CREATE の間に InitializeFlatSB より前の
 * FlatSB_SetScrollProp (redraw -1)、FlatSB_SetScrollInfo (縦と横、fMask 0x17、最小と最大 0、ページは客領域の大きさ)、
 * InitializeFlatSB、その後の FlatSB_SetScrollProp (redraw 0)。
 *
 * 実行ファイルは体験版と同じくコモンコントロール版 6 の manifest を持つ (guest/flatsb.rc)。呼ぶたびに、答え・最後のエラー (前に
 * 1234)・フォームへ届いたメッセージ・様式・客領域の大きさ・GetScrollInfo の答えを書く。
 *
 * 続いて、同じ隠れたフォームへ体験版が呼ぶ RedrawWindow (0x485)、WM_SETFONT の DefWindowProcA、SetWindowPos
 * (NOZORDER | NOACTIVATE、大きさと位置の変更) を呼ぶ。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI InitializeFlatSB(HWND hwnd);
IMPORT LONG WINAPI UninitializeFlatSB(HWND hwnd);
IMPORT BOOL WINAPI FlatSB_SetScrollProp(HWND hwnd, UINT index, int value, BOOL redraw);
IMPORT BOOL WINAPI FlatSB_GetScrollProp(HWND hwnd, int index, int *value);
IMPORT int WINAPI FlatSB_SetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI FlatSB_GetScrollPos(HWND hwnd, int bar);
IMPORT BOOL WINAPI FlatSB_GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT BOOL WINAPI FlatSB_ShowScrollBar(HWND hwnd, int bar, BOOL show);
IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);
IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, HANDLE region, UINT flags);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT HANDLE WINAPI GetStockObject(int index);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HINSTANCE module, LPCSTR name);

#define MARK 1234u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define WS_FORM 0x06CA0000u
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u

static const char CLASS_NAME[] = "SakeFlat";
static int depth;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void words(const char *name, const DWORD *at, int count) {
    int i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i == 0 ? "=" : ",");
        put_hex(at[i]);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (depth == 0 || msg == 0x007Fu || msg >= 0xC000u) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("  msg");
    put_value("", msg);
    put_value(" wparam", msg == WM_SETFONT ? wparam != 0 : wparam);
    if (msg == 0x0046u || msg == 0x0047u) {
        const DWORD *at = (const DWORD *)lparam;
        words(" pos", at + 2, 5);
    } else if (msg == 0x0083u) {
        words(" rect", (const DWORD *)lparam, 4);
    } else if (msg == 0x0003u || msg == 0x0005u || msg == WM_SETFONT) {
        put_value(" lparam", (DWORD)lparam);
    }
    put("\r\n");
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put("  end");
    put_value("", msg);
    put_value(" result", (DWORD)result);
    if (msg == 0x0083u) {
        words(" rect", (const DWORD *)lparam, 4);
    }
    put("\r\n");
    return result;
}

static HWND form;

static void begin(void) {
    depth = 1;
    SetLastError(MARK);
}

static void state(void) {
    SCROLLINFO info;
    RECT rect;
    int bar;
    put_value("  style", (DWORD)GetWindowLongA(form, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(form, GWL_EXSTYLE));
    GetWindowRect(form, &rect);
    words(" window", (const DWORD *)&rect, 4);
    GetClientRect(form, &rect);
    words(" client", (const DWORD *)&rect, 4);
    put("\r\n");
    for (bar = 0; bar < 2; bar++) {
        DWORD i;
        DWORD *at = (DWORD *)&info;
        BOOL ok;
        for (i = 0; i < sizeof info / 4; i++) {
            at[i] = 0xEEEEEEEEu;
        }
        info.size = sizeof info;
        info.mask = 0x17;
        SetLastError(MARK);
        ok = GetScrollInfo(form, bar, &info);
        put_value(bar == 0 ? "  horizontal" : "  vertical", (DWORD)ok);
        put_value(" error", GetLastError());
        words(" info", at, 7);
        put("\r\n");
    }
}

static void end(const char *name, DWORD value) {
    DWORD error = GetLastError();
    depth = 0;
    put(name);
    put_value("", value);
    put_value(" error", error);
    put("\r\n");
}

static void prop(const char *name, UINT index, int value, BOOL redraw) {
    BOOL answer;
    int got = 0x5555;
    begin();
    answer = FlatSB_SetScrollProp(form, index, value, redraw);
    end(name, (DWORD)answer);
    begin();
    answer = FlatSB_GetScrollProp(form, (int)index, &got);
    end("  getprop", (DWORD)answer);
    line("  value", (DWORD)got);
}

static void scroll(const char *name, int bar, UINT page, BOOL redraw) {
    SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 0, 0, 0, 0};
    int answer;
    info.page = page;
    begin();
    answer = FlatSB_SetScrollInfo(form, bar, &info, redraw);
    end(name, (DWORD)answer);
    state();
}

static void props(const char *name, BOOL redraw) {
    static const UINT index[8] = {0x100, 0x200, 0x40, 0x80, 0x1, 0x2, 0x10, 0x20};
    static const int value[8] = {0, 0, 0xFFFFFF, 0xFFFFFF, 0x10, 0x10, 0x10, 0x10};
    int i;
    for (i = 0; i < 8; i++) {
        put(name);
        put_value(" index", index[i]);
        put(" ");
        prop("set", index[i], value[i], redraw);
    }
}

static void place(const char *name, int x, int y, int cx, int cy, UINT flags) {
    BOOL answer;
    begin();
    answer = SetWindowPos(form, NULL, x, y, cx, cy, flags);
    end(name, (DWORD)answer);
    state();
}

void entry(void) {
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, CLASS_NAME};
    HANDLE font;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flatsb: start\r\n");
    line("version6", GetProcAddress(GetModuleHandleA("comctl32.dll"), "TaskDialogIndirect") != NULL);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    form = CreateWindowExA(0x10000, CLASS_NAME, "form", WS_FORM, 0x17D, 0xEB, 0x140, 0xF0, NULL, NULL, wc.instance, NULL);
    line("form", form != NULL);
    state();
    props("before", -1);
    scroll("vertical.set", 1, 0xCA, TRUE);
    scroll("horizontal.set", 0, 0x131, TRUE);
    begin();
    end("initialize", (DWORD)InitializeFlatSB(form));
    state();
    begin();
    end("initialize.again", (DWORD)InitializeFlatSB(form));
    begin();
    end("initialize.null", (DWORD)InitializeFlatSB(NULL));
    props("after", 0);
    scroll("vertical.after", 1, 0xCA, TRUE);
    scroll("horizontal.after", 0, 0x131, TRUE);
    begin();
    end("setpos", (DWORD)FlatSB_SetScrollPos(form, 1, 0, TRUE));
    begin();
    end("getpos", (DWORD)FlatSB_GetScrollPos(form, 1));
    begin();
    end("show.hide", (DWORD)FlatSB_ShowScrollBar(form, 1, FALSE));
    state();
    begin();
    end("uninitialize", (DWORD)UninitializeFlatSB(form));

    begin();
    end("redraw.485", (DWORD)RedrawWindow(form, NULL, NULL, 0x485));
    begin();
    end("update.rect", (DWORD)GetUpdateRect(form, &rect, FALSE));
    begin();
    end("redraw.hidden.updatenow", (DWORD)RedrawWindow(form, NULL, NULL, 0x585));

    font = GetStockObject(17);
    begin();
    end("setfont", (DWORD)SendMessageA(form, WM_SETFONT, (WPARAM)font, 1));
    begin();
    end("getfont", (DWORD)SendMessageA(form, WM_GETFONT, 0, 0));
    begin();
    end("setfont.direct", (DWORD)DefWindowProcA(form, WM_SETFONT, (WPARAM)font, 1));

    place("place.move.same.size", 0x160, 0x108, 0x140, 0xF0, 0x14);
    place("place.again", 0x160, 0x108, 0x140, 0xF0, 0x14);
    place("place.size", 0x160, 0x108, 0x150, 0x100, 0x14);
    place("place.move.size", 0x100, 0x80, 0x140, 0xF0, 0x14);
    depth = 1;
    DestroyWindow(form);
    depth = 0;
    put("flatsb: exit\r\n");
    ExitProcess(42);
}

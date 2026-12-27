/*
 * CS_PARENTDC のクラスのウィンドウの DC の切り抜き (user32 の GetDC・BeginPaint)。
 *
 * 見える親の中の子に、様式を変えて GetDC と WM_PAINT の DC の GetClipBox を書く。親の WS_CLIPCHILDREN、子の
 * WS_CLIPSIBLINGS と WS_CLIPCHILDREN、親のクラスの CS_OWNDC・CS_CLASSDC、親からはみ出た子、押しボタンと静的な
 * コントロール。DC の数値は書かない。
 */
#include "proclog.h"

#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WS_CLIPSIBLINGS 0x04000000u
#define WS_CLIPCHILDREN 0x02000000u

IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *rect);

typedef struct {
    HANDLE dc;
    BOOL erase;
    RECT rect;
    BOOL restore, update;
    unsigned char reserved[32];
} PAINT;

IMPORT HANDLE WINAPI BeginPaint(HWND hwnd, PAINT *paint);
IMPORT BOOL WINAPI EndPaint(HWND hwnd, const PAINT *paint);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);

static void put_clip(const char *name, HANDLE dc) {
    RECT box = {-1, -1, -1, -1};
    put(name);
    put_value(" clip", (DWORD)GetClipBox(dc, &box));
    put_rect(" box", &box);
    put("\r\n");
}

static LRESULT CALLBACK child_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_PAINT) {
        PAINT paint;
        HANDLE dc = BeginPaint(hwnd, &paint);
        put_rect(" paint", &paint.rect);
        put_clip("", dc);
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void a_class(const WCHAR *name, UINT style, WNDPROC proc) {
    WNDCLASSEXW wc;
    wc.size = sizeof(wc);
    wc.style = style;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    wc.icon_small = NULL;
    put_value("class", RegisterClassExW(&wc) != 0);
    put("\r\n");
}

static void read_clip(const char *name, HWND window) {
    HANDLE dc = GetDC(window);
    put_clip(name, dc);
    ReleaseDC(window, dc);
}

static void repaint(const char *name, HWND window, const RECT *rect) {
    put(name);
    InvalidateRect(window, rect, FALSE);
    UpdateWindow(window);
    put("\r\n");
}

static void run(const char *name, const WCHAR *parent_class, DWORD parent_style, const WCHAR *child_class, DWORD child_style, int x) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND parent = CreateWindowExW(0, parent_class, L"p", WS_POPUP | WS_VISIBLE | parent_style, 100, 100, 300, 200, NULL, NULL, module, NULL);
    HWND child = CreateWindowExW(0, child_class, L"c", WS_CHILD | WS_VISIBLE | child_style, x, 33, 50, 20, parent, (HMENU)1, module, NULL);
    HWND other = CreateWindowExW(0, L"SakeChild", L"o", WS_CHILD | WS_VISIBLE, 100, 100, 40, 30, parent, (HMENU)2, module, NULL);
    static const RECT part = {5, 5, 20, 10};
    put(name);
    put_value(" made", parent != NULL && child != NULL && other != NULL);
    put("\r\n");
    UpdateWindow(parent);
    read_clip("get", child);
    read_clip("sibling", other);
    repaint("whole", child, NULL);
    repaint("part", child, &part);
    DestroyWindow(parent);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("parentdc: start\r\n");
    a_class(L"SakeParent", 0, DefWindowProcW);
    a_class(L"SakeOwnParent", 0x0020u, DefWindowProcW);
    a_class(L"SakeClassParent", 0x0040u, DefWindowProcW);
    a_class(L"SakeChild", 0, child_proc);
    a_class(L"SakeShared", 0x0080u, child_proc);
    a_class(L"SakeSharedOwn", 0x00A0u, child_proc);
    run("plain", L"SakeParent", 0, L"SakeChild", 0, 15);
    run("shared", L"SakeParent", 0, L"SakeShared", 0, 15);
    run("clipchildren", L"SakeParent", WS_CLIPCHILDREN, L"SakeShared", 0, 15);
    run("clipsiblings", L"SakeParent", 0, L"SakeShared", WS_CLIPSIBLINGS, 15);
    run("childclips", L"SakeParent", 0, L"SakeShared", WS_CLIPCHILDREN, 15);
    run("outside", L"SakeParent", 0, L"SakeShared", 0, 280);
    run("ownparent", L"SakeOwnParent", 0, L"SakeShared", 0, 15);
    run("classparent", L"SakeClassParent", 0, L"SakeShared", 0, 15);
    run("sharedown", L"SakeParent", 0, L"SakeSharedOwn", 0, 15);
    run("button", L"SakeParent", 0, L"Button", 0, 15);
    run("static", L"SakeParent", 0, L"Static", 0, 15);
    run("edit", L"SakeParent", 0, L"Edit", 0, 15);
    put("parentdc: end\r\n");
    ExitProcess(42);
}

/*
 * x64 のウィンドウのあるプログラムがよく呼ぶ関数の縦断シナリオ: GDI の物と描画、矩形、メニュー、ワイド文字のウィンドウと
 * メッセージ、ポインタやハンドルを持つ構造体の受け渡し、kernel32 と shlwapi の文字列と情報。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル、
 * アトム、時刻、番地) を含めない。
 */
#include "out.h"

typedef void *HWND, *HDC, *HGDIOBJ, *HMENU, *HINSTANCE, *HBRUSH;
typedef unsigned short WCHAR;
typedef unsigned int UINT;
typedef unsigned long long QWORD;
typedef unsigned long long WPARAM;
typedef long long LPARAM;
typedef long long LRESULT;
typedef LRESULT(WINAPI *WNDPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    LONG left, top, right, bottom;
} RECT;
typedef struct {
    LONG x, y;
} POINT;
typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    HBRUSH background;
    const WCHAR *menu_name;
    const WCHAR *class_name;
    void *small_icon;
} WNDCLASSEXW;
typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    HBRUSH background;
    const char *menu_name;
    const char *class_name;
} WNDCLASSA;
typedef struct {
    HWND hwnd;
    UINT message;
    WPARAM wparam;
    LPARAM lparam;
    DWORD time;
    POINT pt;
} MSG;
typedef struct {
    HDC dc;
    BOOL erase;
    RECT paint;
    BOOL restore;
    BOOL update;
    unsigned char reserved[32];
} PAINTSTRUCT;
typedef struct {
    DWORD size, major, minor, build, platform;
    WCHAR service_pack[128];
} OSVERSIONINFOW;
typedef struct {
    unsigned short architecture, reserved;
    DWORD page_size;
    void *minimum;
    void *maximum;
    QWORD active_mask;
    DWORD processors, type, granularity;
    unsigned short level, revision;
} SYSTEM_INFO;

IMPORT HINSTANCE WINAPI GetModuleHandleW(const WCHAR *name);
IMPORT HDC WINAPI GetDC(HWND);
IMPORT int WINAPI ReleaseDC(HWND, HDC);
IMPORT HDC WINAPI CreateCompatibleDC(HDC);
IMPORT BOOL WINAPI DeleteDC(HDC);
IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC, int, int);
IMPORT HGDIOBJ WINAPI SelectObject(HDC, HGDIOBJ);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ);
IMPORT HBRUSH WINAPI CreateSolidBrush(DWORD);
IMPORT HGDIOBJ WINAPI CreatePen(int, int, DWORD);
IMPORT int WINAPI FillRect(HDC, const RECT *, HBRUSH);
IMPORT DWORD WINAPI GetPixel(HDC, int, int);
IMPORT HGDIOBJ WINAPI GetStockObject(int);
IMPORT BOOL WINAPI Rectangle(HDC, int, int, int, int);
IMPORT BOOL WINAPI MoveToEx(HDC, int, int, POINT *);
IMPORT BOOL WINAPI LineTo(HDC, int, int);
IMPORT DWORD WINAPI SetTextColor(HDC, DWORD);
IMPORT int WINAPI SetBkMode(HDC, int);
IMPORT DWORD WINAPI SetBkColor(HDC, DWORD);
IMPORT int WINAPI SaveDC(HDC);
IMPORT BOOL WINAPI RestoreDC(HDC, int);
IMPORT int WINAPI SetROP2(HDC, int);
IMPORT int WINAPI GetROP2(HDC);
IMPORT BOOL WINAPI SetWindowOrgEx(HDC, int, int, POINT *);
IMPORT BOOL WINAPI DPtoLP(HDC, POINT *, int);
IMPORT BOOL WINAPI PatBlt(HDC, int, int, int, int, DWORD);
IMPORT HGDIOBJ WINAPI CreateRectRgn(int, int, int, int);
IMPORT HGDIOBJ WINAPI CreateRectRgnIndirect(const RECT *);
IMPORT int WINAPI CombineRgn(HGDIOBJ, HGDIOBJ, HGDIOBJ, int);
IMPORT int WINAPI SelectClipRgn(HDC, HGDIOBJ);
IMPORT int WINAPI IntersectClipRect(HDC, int, int, int, int);
IMPORT BOOL WINAPI RectVisible(HDC, const RECT *);
IMPORT HBRUSH WINAPI GetSysColorBrush(int);
IMPORT BOOL WINAPI IntersectRect(RECT *, const RECT *, const RECT *);
IMPORT BOOL WINAPI OffsetRect(RECT *, int, int);
IMPORT BOOL WINAPI InflateRect(RECT *, int, int);
IMPORT BOOL WINAPI EqualRect(const RECT *, const RECT *);
IMPORT BOOL WINAPI SetRectEmpty(RECT *);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuW(HMENU, UINT, QWORD, const WCHAR *);
IMPORT BOOL WINAPI InsertMenuW(HMENU, UINT, UINT, QWORD, const WCHAR *);
IMPORT BOOL WINAPI ModifyMenuW(HMENU, UINT, UINT, QWORD, const WCHAR *);
IMPORT int WINAPI GetMenuItemCount(HMENU);
IMPORT UINT WINAPI GetMenuItemID(HMENU, int);
IMPORT HMENU WINAPI GetSubMenu(HMENU, int);
IMPORT DWORD WINAPI CheckMenuItem(HMENU, UINT, UINT);
IMPORT UINT WINAPI GetMenuState(HMENU, UINT, UINT);
IMPORT BOOL WINAPI EnableMenuItem(HMENU, UINT, UINT);
IMPORT BOOL WINAPI CheckMenuRadioItem(HMENU, UINT, UINT, UINT, UINT);
IMPORT int WINAPI GetMenuStringW(HMENU, UINT, WCHAR *, int, UINT);
IMPORT BOOL WINAPI RemoveMenu(HMENU, UINT, UINT);
IMPORT BOOL WINAPI DeleteMenu(HMENU, UINT, UINT);
IMPORT BOOL WINAPI DestroyMenu(HMENU);
IMPORT HDC WINAPI BeginPaint(HWND, PAINTSTRUCT *);
IMPORT BOOL WINAPI EndPaint(HWND, const PAINTSTRUCT *);
IMPORT LRESULT WINAPI DefWindowProcW(HWND, UINT, WPARAM, LPARAM);
IMPORT unsigned short WINAPI RegisterClassExW(const WNDCLASSEXW *);
IMPORT BOOL WINAPI UnregisterClassW(const WCHAR *, HINSTANCE);
IMPORT HWND WINAPI CreateWindowExW(DWORD, const WCHAR *, const WCHAR *, DWORD, int, int, int, int, HWND, HMENU, HINSTANCE, void *);
IMPORT unsigned short WINAPI RegisterClassA(const WNDCLASSA *);
IMPORT LRESULT WINAPI DefWindowProcA(HWND, UINT, WPARAM, LPARAM);
IMPORT BOOL WINAPI UnregisterClassA(const char *, HINSTANCE);
IMPORT HWND WINAPI CreateWindowExA(DWORD, const char *, const char *, DWORD, int, int, int, int, HWND, HMENU, HINSTANCE, void *);
IMPORT BOOL WINAPI DestroyWindow(HWND);
IMPORT BOOL WINAPI IsWindow(HWND);
IMPORT HWND WINAPI GetParent(HWND);
IMPORT BOOL WINAPI IsChild(HWND, HWND);
IMPORT HWND WINAPI GetDlgItem(HWND, int);
IMPORT int WINAPI GetDlgCtrlID(HWND);
IMPORT BOOL WINAPI SetWindowTextW(HWND, const WCHAR *);
IMPORT int WINAPI GetWindowTextLengthW(HWND);
IMPORT int WINAPI GetWindowTextW(HWND, WCHAR *, int);
IMPORT BOOL WINAPI SetDlgItemInt(HWND, int, UINT, BOOL);
IMPORT UINT WINAPI GetDlgItemInt(HWND, int, BOOL *, BOOL);
IMPORT BOOL WINAPI SetDlgItemTextA(HWND, int, const char *);
IMPORT UINT WINAPI GetDlgItemTextA(HWND, int, char *, int);
IMPORT LRESULT WINAPI SendMessageW(HWND, UINT, WPARAM, LPARAM);
IMPORT int WINAPI GetClassNameW(HWND, WCHAR *, int);
IMPORT LONG WINAPI GetWindowLongW(HWND, int);
IMPORT BOOL WINAPI SetPropW(HWND, const WCHAR *, HANDLE);
IMPORT HANDLE WINAPI GetPropW(HWND, const WCHAR *);
IMPORT HANDLE WINAPI RemovePropW(HWND, const WCHAR *);
IMPORT BOOL WINAPI MoveWindow(HWND, int, int, int, int, BOOL);
IMPORT BOOL WINAPI GetWindowRect(HWND, RECT *);
IMPORT BOOL WINAPI GetClientRect(HWND, RECT *);
IMPORT void *WINAPI BeginDeferWindowPos(int);
IMPORT void *WINAPI DeferWindowPos(void *, HWND, HWND, int, int, int, int, UINT);
IMPORT BOOL WINAPI EndDeferWindowPos(void *);
IMPORT BOOL WINAPI ClientToScreen(HWND, POINT *);
IMPORT BOOL WINAPI ScreenToClient(HWND, POINT *);
IMPORT int WINAPI MapWindowPoints(HWND, HWND, POINT *, UINT);
IMPORT BOOL WINAPI PeekMessageW(MSG *, HWND, UINT, UINT, UINT);
IMPORT LRESULT WINAPI DispatchMessageW(const MSG *);
IMPORT BOOL WINAPI PostMessageW(HWND, UINT, WPARAM, LPARAM);
IMPORT BOOL WINAPI TranslateMessage(const MSG *);
IMPORT UINT WINAPI RegisterWindowMessageW(const WCHAR *);
IMPORT BOOL WINAPI GetVersionExW(OSVERSIONINFOW *);
IMPORT void WINAPI GetNativeSystemInfo(SYSTEM_INFO *);
IMPORT HANDLE WINAPI CreateMutexW(void *, BOOL, const WCHAR *);
IMPORT void *WINAPI GlobalAlloc(UINT, SIZE_T);
IMPORT SIZE_T WINAPI GlobalSize(void *);
IMPORT void *WINAPI GlobalFree(void *);
IMPORT void *WINAPI LocalAlloc(UINT, SIZE_T);
IMPORT WCHAR *WINAPI lstrcpyW(WCHAR *, const WCHAR *);
IMPORT WCHAR *WINAPI lstrcatW(WCHAR *, const WCHAR *);
IMPORT int WINAPI lstrlenW(const WCHAR *);
IMPORT int WINAPI lstrcmpiW(const WCHAR *, const WCHAR *);
IMPORT int WINAPI CompareStringOrdinal(const WCHAR *, int, const WCHAR *, int, BOOL);
IMPORT WCHAR *WINAPI CharLowerW(WCHAR *);
IMPORT WCHAR *WINAPI PathCombineW(WCHAR *, const WCHAR *, const WCHAR *);
IMPORT WCHAR *WINAPI PathFindExtensionW(const WCHAR *);
IMPORT WCHAR *WINAPI PathFindFileNameW(const WCHAR *);
IMPORT int WINAPI PathGetDriveNumberW(const WCHAR *);
IMPORT void WINAPI PathRemoveExtensionW(WCHAR *);
IMPORT BOOL WINAPI PathRemoveFileSpecW(WCHAR *);
IMPORT BOOL WINAPI PathAppendW(WCHAR *, const WCHAR *);
IMPORT void WINAPI PathStripPathW(WCHAR *);
IMPORT void WINAPI ColorRGBToHLS(DWORD, unsigned short *, unsigned short *, unsigned short *);
IMPORT DWORD WINAPI ColorHLSToRGB(unsigned short, unsigned short, unsigned short);
IMPORT DWORD WINAPI ColorAdjustLuma(DWORD, int, BOOL);
IMPORT BOOL WINAPI PathIsNetworkPathA(const char *);
IMPORT BOOL WINAPI PathIsNetworkPathW(const WCHAR *);
IMPORT BOOL WINAPI PathIsRelativeW(const WCHAR *);

static void put_wide(const char *name, const WCHAR *text) {
    char narrow[128];
    int i = 0;
    while (i < 127 && text[i] != 0) {
        narrow[i] = (char)text[i];
        i++;
    }
    narrow[i] = 0;
    put(name);
    put("=");
    put(narrow);
    put("\r\n");
}

static void put_rect(const char *name, const RECT *r) {
    put(name);
    put("=");
    put_hex((DWORD)r->left);
    put(",");
    put_hex((DWORD)r->top);
    put(",");
    put_hex((DWORD)r->right);
    put(",");
    put_hex((DWORD)r->bottom);
    put("\r\n");
}

static void drawing(void) {
    HDC screen = GetDC(0);
    HDC dc = CreateCompatibleDC(screen);
    HGDIOBJ bitmap = CreateCompatibleBitmap(screen, 16, 16);
    HGDIOBJ previous = SelectObject(dc, bitmap);
    line("objects", dc != 0 && bitmap != 0 && previous != 0);
    HBRUSH red = CreateSolidBrush(0x0000ff);
    HGDIOBJ pen = CreatePen(0, 1, 0x00ff00);
    RECT all = {0, 0, 16, 16};
    line("filled", (DWORD)FillRect(dc, &all, red) != 0);
    line("pixel", GetPixel(dc, 3, 3));
    HGDIOBJ white = GetStockObject(0);
    HGDIOBJ old_brush = SelectObject(dc, white);
    HGDIOBJ old_pen = SelectObject(dc, pen);
    Rectangle(dc, 2, 2, 12, 12);
    line("edge", GetPixel(dc, 2, 2));
    line("inside", GetPixel(dc, 5, 5));
    line("reselect", SelectObject(dc, old_brush) == white);
    POINT from = {0, 0};
    MoveToEx(dc, 1, 14, 0);
    MoveToEx(dc, 9, 14, &from);
    line("from.x", (DWORD)from.x);
    line("from.y", (DWORD)from.y);
    LineTo(dc, 14, 14);
    line("line", GetPixel(dc, 10, 14));
    line("text", SetTextColor(dc, 0x123456));
    line("text again", SetTextColor(dc, 0));
    line("mode", (DWORD)SetBkMode(dc, 1));
    line("background", SetBkColor(dc, 0x654321));
    line("saved", (DWORD)SaveDC(dc));
    SetROP2(dc, 6);
    line("rop", (DWORD)GetROP2(dc));
    RestoreDC(dc, -1);
    line("rop restored", (DWORD)GetROP2(dc));
    POINT points[2] = {{3, 4}, {5, 6}};
    POINT origin = {0, 0};
    SetWindowOrgEx(dc, 1, 2, &origin);
    DPtoLP(dc, points, 2);
    line("logical.x", (DWORD)points[1].x);
    line("logical.y", (DWORD)points[1].y);
    SetWindowOrgEx(dc, 0, 0, 0);
    PatBlt(dc, 0, 0, 16, 16, 0x00000042);
    line("black", GetPixel(dc, 7, 7));
    HGDIOBJ region = CreateRectRgn(1, 1, 8, 8);
    HGDIOBJ other = CreateRectRgnIndirect(&all);
    line("region", (DWORD)CombineRgn(other, region, other, 1));
    line("selected", (DWORD)SelectClipRgn(dc, region));
    line("clip", (DWORD)IntersectClipRect(dc, 0, 0, 4, 4));
    line("visible", (DWORD)RectVisible(dc, &all));
    SelectClipRgn(dc, 0);
    SelectObject(dc, old_pen);
    SelectObject(dc, previous);
    line("deleted", DeleteObject(pen) && DeleteObject(red) && DeleteObject(bitmap) && DeleteObject(region) && DeleteObject(other));
    DeleteDC(dc);
    line("released", (DWORD)ReleaseDC(0, screen));
    line("button face", GetSysColorBrush(15) != 0);
}

static void rectangles(void) {
    RECT a = {0, 0, 10, 10};
    RECT b = {5, 5, 20, 20};
    RECT c;
    line("intersect", (DWORD)IntersectRect(&c, &a, &b));
    put_rect("shared", &c);
    OffsetRect(&c, -7, 3);
    InflateRect(&c, 2, 2);
    put_rect("moved", &c);
    line("equal", (DWORD)EqualRect(&a, &b));
    SetRectEmpty(&c);
    put_rect("empty", &c);
}

static void menus(void) {
    WCHAR text[64];
    HMENU menu = CreateMenu();
    HMENU popup = CreatePopupMenu();
    AppendMenuW(popup, 0, 101, u"open");
    AppendMenuW(popup, 0x800, 0, 0);
    AppendMenuW(popup, 0, 102, u"close");
    line("append", (DWORD)AppendMenuW(menu, 0x10, (QWORD)popup, u"file"));
    InsertMenuW(popup, 1, 0x400, 103, u"save");
    line("count", (DWORD)GetMenuItemCount(popup));
    line("id", GetMenuItemID(popup, 1));
    line("sub", GetSubMenu(menu, 0) == popup);
    line("checked", CheckMenuItem(popup, 101, 8));
    line("state", GetMenuState(popup, 101, 0));
    line("enabled", (DWORD)EnableMenuItem(popup, 102, 1));
    line("radio", (DWORD)CheckMenuRadioItem(popup, 101, 103, 103, 0));
    line("length", (DWORD)GetMenuStringW(popup, 103, text, 64, 0));
    put_wide("item", text);
    ModifyMenuW(popup, 103, 0, 104, u"other");
    line("modified", GetMenuItemID(popup, 1));
    line("removed", (DWORD)RemoveMenu(popup, 104, 0));
    line("deleted", (DWORD)DeleteMenu(popup, 101, 0));
    line("left", (DWORD)GetMenuItemCount(popup));
    line("destroyed", (DWORD)DestroyMenu(menu));
}

static LRESULT WINAPI procedure(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x000F) {
        PAINTSTRUCT paint;
        HDC dc = BeginPaint(hwnd, &paint);
        line("painting", dc != 0 && paint.dc == dc);
        EndPaint(hwnd, &paint);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void windows(void) {
    HINSTANCE instance = GetModuleHandleW(0);
    static WNDCLASSEXW wc;
    wc.size = sizeof(wc);
    wc.proc = procedure;
    wc.instance = instance;
    wc.class_name = u"x64gui";
    line("registered", RegisterClassExW(&wc) != 0);
    static WNDCLASSA plain;
    plain.proc = DefWindowProcA;
    plain.instance = instance;
    plain.class_name = "x64child";
    line("plain", RegisterClassA(&plain) != 0);
    HWND hwnd = CreateWindowExW(0, u"x64gui", u"first", 0x80000000u, 10, 20, 300, 200, 0, 0, instance, 0);
    HWND child = CreateWindowExA(0, "x64child", "child", 0x40000000u, 1, 2, 30, 40, hwnd, (HMENU)7, instance, 0);
    line("created", hwnd != 0 && child != 0);
    line("parent", GetParent(child) == hwnd && IsChild(hwnd, child) && GetDlgItem(hwnd, 7) == child);
    line("id", (DWORD)GetDlgCtrlID(child));
    WCHAR text[64];
    line("set", (DWORD)SetWindowTextW(hwnd, u"second"));
    line("length", (DWORD)GetWindowTextLengthW(hwnd));
    GetWindowTextW(hwnd, text, 64);
    put_wide("title", text);
    SetDlgItemInt(hwnd, 7, 4096, 0);
    BOOL translated = 0;
    line("number", GetDlgItemInt(hwnd, 7, &translated, 0));
    SetDlgItemTextA(hwnd, 7, "typed");
    char narrow[16];
    line("item length", GetDlgItemTextA(hwnd, 7, narrow, 16));
    line("sent", (DWORD)SendMessageW(hwnd, 0x000D, 64, (LPARAM)text));
    put_wide("got", text);
    line("class", (DWORD)GetClassNameW(hwnd, text, 64));
    put_wide("name", text);
    line("style", (DWORD)GetWindowLongW(child, -16) & 0x40000000u);
    line("property", (DWORD)SetPropW(hwnd, u"key", (HANDLE)0x1234));
    line("value", (DWORD)(SIZE_T)GetPropW(hwnd, u"key"));
    line("taken", (DWORD)(SIZE_T)RemovePropW(hwnd, u"key"));
    RECT r;
    MoveWindow(hwnd, 30, 40, 200, 100, 0);
    GetWindowRect(hwnd, &r);
    put_rect("window", &r);
    GetClientRect(hwnd, &r);
    put_rect("client", &r);
    void *batch = BeginDeferWindowPos(1);
    batch = DeferWindowPos(batch, child, 0, 5, 6, 50, 60, 0x14);
    line("deferred", (DWORD)EndDeferWindowPos(batch));
    GetClientRect(child, &r);
    put_rect("child", &r);
    POINT point = {0, 0};
    ClientToScreen(child, &point);
    line("screen.x", (DWORD)point.x);
    line("screen.y", (DWORD)point.y);
    MapWindowPoints(child, hwnd, &point, 1);
    ScreenToClient(hwnd, &point);
    MSG msg;
    while (PeekMessageW(&msg, 0, 0, 0, 1)) {
        DispatchMessageW(&msg);
    }
    line("posted", (DWORD)PostMessageW(hwnd, 0x8001, 5, -6));
    line("peeked", (DWORD)PeekMessageW(&msg, hwnd, 0x8001, 0x8001, 1));
    line("same", msg.hwnd == hwnd);
    line("wparam", (DWORD)msg.wparam);
    line("lparam", (DWORD)((QWORD)msg.lparam >> 32));
    line("translated", (DWORD)TranslateMessage(&msg));
    line("private", RegisterWindowMessageW(u"sake x64gui") != 0);
    DestroyWindow(hwnd);
    line("alive", IsWindow(child));
    line("unregistered", UnregisterClassW(u"x64gui", instance) && UnregisterClassA("x64child", instance));
}

static void system_values(void) {
    static OSVERSIONINFOW version;
    version.size = sizeof(version);
    line("version", (DWORD)GetVersionExW(&version));
    line("major", version.major);
    line("platform", version.platform);
    SYSTEM_INFO info;
    GetNativeSystemInfo(&info);
    line("architecture", info.architecture);
    line("page", info.page_size);
    line("granularity", info.granularity);
    line("high maximum", (DWORD)((QWORD)info.maximum >> 32));
    HANDLE mutex = CreateMutexW(0, 0, u"sake-x64gui");
    line("mutex", mutex != 0);
    HANDLE second = CreateMutexW(0, 0, u"sake-x64gui");
    line("again", GetLastError());
    CloseHandle(second);
    CloseHandle(mutex);
    void *block = GlobalAlloc(0x40, 100);
    line("block", block != 0 && GlobalSize(block) >= 100);
    line("freed", GlobalFree(block) == 0);
    void *local = LocalAlloc(0x40, 8);
    line("local", local != 0);
    WCHAR text[64];
    lstrcpyW(text, u"Alpha");
    line("strlen", (DWORD)lstrlenW(text));
    line("compare", (DWORD)lstrcmpiW(text, u"alpha"));
    line("ordinal", (DWORD)CompareStringOrdinal(text, -1, u"Alpha", -1, 0));
    CharLowerW(text);
    put_wide("lower", text);
    line("character", (DWORD)(SIZE_T)CharLowerW((WCHAR *)(SIZE_T)'Q'));
    lstrcatW(text, u"Beta");
    put_wide("cat", text);
}

static void colors(void) {
    unsigned short hue = 0, luminance = 0, saturation = 0;
    ColorRGBToHLS(0x123456, &hue, &luminance, &saturation);
    line("hls", ((DWORD)hue << 16) | ((DWORD)luminance << 8) | saturation);
    line("rgb", ColorHLSToRGB(hue, luminance, saturation));
    line("adjusted", ColorAdjustLuma(0x123456, 333, 1));
}

static void paths(void) {
    WCHAR path[260];
    PathCombineW(path, u"C:\\dir\\sub", u"..\\file.txt");
    put_wide("combined", path);
    put_wide("extension", PathFindExtensionW(path));
    put_wide("base", PathFindFileNameW(path));
    line("drive", (DWORD)PathGetDriveNumberW(path));
    PathRemoveExtensionW(path);
    put_wide("plain", path);
    line("removed", (DWORD)PathRemoveFileSpecW(path));
    put_wide("folder", path);
    PathAppendW(path, u"next");
    put_wide("appended", path);
    PathStripPathW(path);
    put_wide("stripped", path);
    line("relative", (DWORD)PathIsRelativeW(path));
    line("network", (DWORD)PathIsNetworkPathW(u"\\\\server\\share"));
    line("local", (DWORD)PathIsNetworkPathA("C:\\dir"));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    windows();
    drawing();
    rectangles();
    menus();
    system_values();
    paths();
    colors();
    ExitProcess(42);
}

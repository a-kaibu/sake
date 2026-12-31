/*
 * x64 のウィンドウのあるアプリが呼ぶ user32 の関数の縦断シナリオ: フォーカス、キー、キャプチャ、キャレット、スクロール、
 * クリップボード、アイコン、メニュー、描画、モニター。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (ハンドル、
 * 位置、画面の大きさ、時刻) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR, ATOM;
typedef unsigned int UINT;
typedef unsigned long long QWORD, WPARAM;
typedef long long LPARAM, LRESULT;
typedef void *HWND, *HDC, *HMENU, *HBRUSH, *HICON, *HCURSOR, *HACCEL, *HINSTANCE, *HRGN;
typedef LRESULT(WINAPI *WNDPROC)(HWND, UINT, WPARAM, LPARAM);
typedef struct { LONG left, top, right, bottom; } RECT;
typedef struct { LONG x, y; } POINT;
typedef struct {
    UINT size, style;
    WNDPROC proc;
    int class_extra, window_extra;
    HINSTANCE instance;
    void *icon, *cursor;
    HBRUSH background;
    const WCHAR *menu_name, *class_name;
    void *small_icon;
} WNDCLASSEXW;
typedef struct { UINT style; WNDPROC proc; int class_extra, window_extra; HINSTANCE instance; HICON icon; HCURSOR cursor; HBRUSH background; const WCHAR *menu; const WCHAR *class_name; } WNDCLASSW;
typedef struct { UINT style; WNDPROC proc; int class_extra, window_extra; HINSTANCE instance; HICON icon; HCURSOR cursor; HBRUSH background; const char *menu; const char *class_name; } WNDCLASSA;
typedef struct { UINT size, style; WNDPROC proc; int class_extra, window_extra; HINSTANCE instance; HICON icon; HCURSOR cursor; HBRUSH background; const char *menu; const char *class_name; HICON small_icon; } WNDCLASSEXA;
typedef struct { HWND hwnd; UINT message; WPARAM wparam; LPARAM lparam; DWORD time; POINT pt; } MSG;
typedef struct { UINT size, mask; int min, max; UINT page; int pos, track; } SCROLLINFO;
typedef struct { DWORD size; RECT monitor, work; DWORD flags; } MONITORINFO;
typedef struct { UINT length, flags, show; POINT min_at, max_at; RECT normal; } WINDOWPLACEMENT;
typedef struct { unsigned char virt; unsigned short key, command; } ACCEL;
IMPORT ATOM WINAPI RegisterClassExW(const WNDCLASSEXW *c);
IMPORT ATOM WINAPI RegisterClassExA(const WNDCLASSEXA *c);
IMPORT ATOM WINAPI RegisterClassW(const WNDCLASSW *c);
IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *c);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI DefWindowProcW(HWND h, UINT m, WPARAM w, LPARAM l);
IMPORT BOOL WINAPI DestroyWindow(HWND h);
IMPORT BOOL WINAPI ShowWindow(HWND h, int show);
IMPORT BOOL WINAPI ShowWindowAsync(HWND h, int show);
IMPORT BOOL WINAPI FlashWindow(HWND h, BOOL invert);
IMPORT BOOL WINAPI FlashWindowEx(void *info);
IMPORT HANDLE WINAPI CopyIcon(HANDLE icon);
IMPORT BOOL WINAPI DrawIcon(HDC dc, int x, int y, HANDLE icon);
IMPORT BOOL WINAPI UpdateWindow(HWND h);
IMPORT BOOL WINAPI IsWindowVisible(HWND h);
IMPORT BOOL WINAPI IsWindowEnabled(HWND h);
IMPORT BOOL WINAPI EnableWindow(HWND h, BOOL enable);
IMPORT BOOL WINAPI IsIconic(HWND h);
IMPORT BOOL WINAPI IsZoomed(HWND h);
IMPORT BOOL WINAPI BringWindowToTop(HWND h);
IMPORT BOOL WINAPI SetForegroundWindow(HWND h);
IMPORT HWND WINAPI SetFocus(HWND h);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI IsWindow(HWND h);
IMPORT HWND WINAPI GetCapture(void);
IMPORT HWND WINAPI SetCapture(HWND h);
IMPORT BOOL WINAPI ReleaseCapture(void);
IMPORT HWND WINAPI GetAncestor(HWND h, UINT kind);
IMPORT HWND WINAPI GetWindow(HWND h, UINT kind);
IMPORT HWND WINAPI GetTopWindow(HWND h);
IMPORT void *WINAPI GetProcessWindowStation(void);
IMPORT void *WINAPI GetThreadDesktop(DWORD thread);
IMPORT BOOL WINAPI GetUserObjectInformationA(void *object, int index, void *data, DWORD length, DWORD *needed);
IMPORT BOOL WINAPI GetUserObjectInformationW(void *object, int index, void *data, DWORD length, DWORD *needed);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND h);
IMPORT HWND WINAPI GetLastActivePopup(HWND h);
IMPORT HWND WINAPI FindWindowW(const WCHAR *cls, const WCHAR *title);
IMPORT int WINAPI GetClassNameA(HWND h, char *name, int size);
IMPORT BOOL WINAPI GetWindowInfo(HWND h, void *info);
IMPORT UINT WINAPI RealGetWindowClassA(HWND h, char *name, UINT size);
IMPORT UINT WINAPI RealGetWindowClassW(HWND h, WCHAR *name, UINT size);
IMPORT int WINAPI GetWindowTextA(HWND h, char *text, int size);
IMPORT int WINAPI GetWindowTextW(HWND h, WCHAR *text, int size);
IMPORT int WINAPI GetWindowTextLengthA(HWND h);
IMPORT int WINAPI GetWindowTextLengthW(HWND h);
IMPORT BOOL WINAPI SetWindowTextA(HWND h, const char *text);
IMPORT BOOL WINAPI SetWindowTextW(HWND h, const WCHAR *text);
IMPORT BOOL WINAPI IsWindowUnicode(HWND h);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex_style, const char *class_name, const char *title, DWORD style, int x, int y, int width, int height, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND h, DWORD *process);
IMPORT BOOL WINAPI GetWindowPlacement(HWND h, WINDOWPLACEMENT *placement);
IMPORT BOOL WINAPI SetWindowPlacement(HWND h, const WINDOWPLACEMENT *placement);
IMPORT BOOL WINAPI SetWindowPos(HWND h, HWND after, int x, int y, int w, int height, UINT flags);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *r, DWORD style, BOOL menu, DWORD ex);
IMPORT BOOL WINAPI InvalidateRect(HWND h, const RECT *r, BOOL erase);
IMPORT BOOL WINAPI ValidateRect(HWND h, const RECT *r);
IMPORT BOOL WINAPI RedrawWindow(HWND h, const RECT *r, HRGN region, UINT flags);
IMPORT int WINAPI GetUpdateRgn(HWND h, HRGN region, BOOL erase);
IMPORT int WINAPI ScrollWindow(HWND h, int x, int y, const RECT *scroll, const RECT *clip);
IMPORT int WINAPI SetScrollInfo(HWND h, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetScrollInfo(HWND h, int bar, SCROLLINFO *info);
IMPORT int WINAPI SetScrollPos(HWND h, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND h, int bar);
IMPORT BOOL WINAPI SetScrollRange(HWND h, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI GetScrollRange(HWND h, int bar, int *min, int *max);
IMPORT BOOL WINAPI ShowScrollBar(HWND h, int bar, BOOL show);
IMPORT BOOL WINAPI CreateCaret(HWND h, void *bitmap, int w, int height);
IMPORT BOOL WINAPI ShowCaret(HWND h);
IMPORT BOOL WINAPI HideCaret(HWND h);
IMPORT BOOL WINAPI SetCaretPos(int x, int y);
IMPORT BOOL WINAPI DestroyCaret(void);
IMPORT short WINAPI GetKeyState(int key);
IMPORT BOOL WINAPI GetKeyboardState(unsigned char *state);
IMPORT BOOL WINAPI GetKeyboardLayoutNameA(char *name);
IMPORT UINT WINAPI MapVirtualKeyA(UINT code, UINT kind);
IMPORT UINT WINAPI MapVirtualKeyExA(UINT code, UINT kind, void *layout);
IMPORT UINT WINAPI MapVirtualKeyExW(UINT code, UINT kind, void *layout);
IMPORT int WINAPI ToAsciiEx(UINT key, UINT scan, const unsigned char *state, unsigned short *out_chars, UINT flags, void *layout);
IMPORT int WINAPI ToUnicode(UINT key, UINT scan, const unsigned char *state, WCHAR *out_chars, int room, UINT flags);
IMPORT int WINAPI ToUnicodeEx(UINT key, UINT scan, const unsigned char *state, WCHAR *out_chars, int room, UINT flags, void *layout);
IMPORT int WINAPI GetKeyboardType(int kind);
IMPORT short WINAPI VkKeyScanA(char c);
IMPORT short WINAPI VkKeyScanW(WCHAR c);
IMPORT short WINAPI VkKeyScanExA(char c, void *layout);
IMPORT short WINAPI VkKeyScanExW(WCHAR c, void *layout);
IMPORT int WINAPI GetKeyNameTextA(long lparam, char *text, int room);
IMPORT int WINAPI GetKeyNameTextW(long lparam, WCHAR *text, int room);
IMPORT int WINAPI GetKeyboardLayoutList(int count, void **list);
IMPORT void *WINAPI ActivateKeyboardLayout(void *layout, UINT flags);
IMPORT void * WINAPI GetKeyboardLayout(DWORD thread);
IMPORT UINT WINAPI MapVirtualKeyW(UINT code, UINT kind);
IMPORT int WINAPI ToAscii(UINT key, UINT scan, const unsigned char *state, unsigned short *out_chars, UINT flags);
IMPORT BOOL WINAPI OemToCharA(const char *from, char *to);
IMPORT BOOL WINAPI CharToOemA(const char *from, char *to);
IMPORT BOOL WINAPI OemToCharBuffA(const char *from, char *to, DWORD length);
IMPORT BOOL WINAPI CharToOemBuffA(const char *from, char *to, DWORD length);
IMPORT char *WINAPI CharLowerA(char *text);
IMPORT DWORD WINAPI CharLowerBuffA(char *text, DWORD length);
IMPORT WCHAR *WINAPI CharLowerW(WCHAR *text);
IMPORT DWORD WINAPI CharLowerBuffW(WCHAR *text, DWORD length);
IMPORT char *WINAPI CharUpperA(char *text);
IMPORT DWORD WINAPI CharUpperBuffA(char *text, DWORD length);
IMPORT WCHAR *WINAPI CharUpperW(WCHAR *text);
IMPORT DWORD WINAPI CharUpperBuffW(WCHAR *text, DWORD length);
IMPORT BOOL WINAPI IsCharAlphaW(WCHAR c);
IMPORT BOOL WINAPI IsCharAlphaA(char c);
IMPORT BOOL WINAPI IsCharAlphaNumericA(char c);
IMPORT BOOL WINAPI IsCharAlphaNumericW(WCHAR c);
IMPORT BOOL WINAPI IsCharUpperW(WCHAR c);
IMPORT BOOL WINAPI IsCharLowerW(WCHAR c);
IMPORT BOOL WINAPI IsCharUpperA(char c);
IMPORT BOOL WINAPI IsCharLowerA(char c);
IMPORT BOOL WINAPI SetRect(RECT *rect, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI CopyRect(RECT *to, const RECT *from);
IMPORT BOOL WINAPI IsRectEmpty(const RECT *rect);
IMPORT BOOL WINAPI UnionRect(RECT *to, const RECT *first, const RECT *second);
IMPORT BOOL WINAPI SubtractRect(RECT *to, const RECT *first, const RECT *second);
IMPORT UINT WINAPI GetDoubleClickTime(void);
IMPORT UINT WINAPI GetCaretBlinkTime(void);
IMPORT LONG WINAPI GetMessageTime(void);
IMPORT DWORD WINAPI GetMessagePos(void);
IMPORT LPARAM WINAPI GetMessageExtraInfo(void);
IMPORT BOOL WINAPI InSendMessage(void);
IMPORT LRESULT WINAPI SendMessageW(HWND h, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI GetMessageW(MSG *m, HWND h, UINT first, UINT last);
IMPORT BOOL WINAPI PostMessageW(HWND h, UINT m, WPARAM w, LPARAM l);
IMPORT LRESULT WINAPI DispatchMessageW(const MSG *m);
IMPORT BOOL WINAPI KillTimer(HWND h, void *id);
IMPORT void *WINAPI SetTimer(HWND h, void *id, UINT elapse, void *proc);
IMPORT BOOL WINAPI GetCursorPos(POINT *p);
IMPORT HCURSOR WINAPI SetCursor(HCURSOR c);
IMPORT int WINAPI ShowCursor(BOOL show);
IMPORT HCURSOR WINAPI LoadCursorW(HINSTANCE i, const void *name);
IMPORT HICON WINAPI LoadIconW(HINSTANCE i, const void *name);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT BOOL WINAPI DestroyCursor(HCURSOR cursor);
IMPORT BOOL WINAPI DrawIconEx(HDC dc, int x, int y, HICON icon, int w, int h, UINT step, HBRUSH brush, UINT flags);
IMPORT HMENU WINAPI LoadMenuW(HINSTANCE i, const void *name);
IMPORT int WINAPI LoadStringA(HINSTANCE i, UINT id, char *text, int size);
IMPORT int WINAPI LoadStringW(HINSTANCE i, UINT id, WCHAR *text, int size);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, void *id, const char *text);
IMPORT BOOL WINAPI InsertMenuA(HMENU menu, UINT before, UINT flags, void *id, const char *text);
IMPORT BOOL WINAPI ModifyMenuA(HMENU menu, UINT item, UINT flags, void *id, const char *text);
IMPORT BOOL WINAPI SetMenu(HWND h, HMENU menu);
IMPORT HMENU WINAPI GetMenu(HWND h);
IMPORT BOOL WINAPI DrawMenuBar(HWND h);
IMPORT BOOL WINAPI SetMenuItemBitmaps(HMENU menu, UINT item, UINT flags, void *unchecked, void *checked);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI IsMenu(HMENU menu);
IMPORT BOOL WINAPI SetMenuDefaultItem(HMENU menu, UINT item, UINT by_position);
IMPORT UINT WINAPI GetMenuDefaultItem(HMENU menu, UINT by_position, UINT flags);
IMPORT LONG WINAPI GetMenuCheckMarkDimensions(void);
IMPORT HACCEL WINAPI CreateAcceleratorTableW(ACCEL *entries, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HACCEL table);
IMPORT HACCEL WINAPI CreateAcceleratorTableA(ACCEL *entries, int count);
IMPORT int WINAPI CopyAcceleratorTableA(HACCEL table, ACCEL *entries, int count);
IMPORT int WINAPI CopyAcceleratorTableW(HACCEL table, ACCEL *entries, int count);
IMPORT int WINAPI TranslateAcceleratorW(HWND h, HACCEL table, MSG *m);
IMPORT int WINAPI TranslateAcceleratorA(HWND h, HACCEL table, MSG *m);
IMPORT BOOL WINAPI OpenClipboard(HWND owner);
IMPORT BOOL WINAPI CloseClipboard(void);
IMPORT BOOL WINAPI EmptyClipboard(void);
IMPORT void * WINAPI SetClipboardData(UINT format, void *handle);
IMPORT void * WINAPI GetClipboardData(UINT format);
IMPORT BOOL WINAPI IsClipboardFormatAvailable(UINT format);
IMPORT UINT WINAPI RegisterClipboardFormatW(const WCHAR *name);
IMPORT UINT WINAPI RegisterClipboardFormatA(const char *name);
IMPORT UINT WINAPI RegisterWindowMessageA(const char *name);
IMPORT UINT WINAPI RegisterWindowMessageW(const WCHAR *name);
IMPORT BOOL WINAPI AddClipboardFormatListener(HWND h);
IMPORT BOOL WINAPI RemoveClipboardFormatListener(HWND h);
IMPORT HWND WINAPI SetClipboardViewer(HWND h);
IMPORT BOOL WINAPI ChangeClipboardChain(HWND remove, HWND next);
IMPORT HDC WINAPI GetWindowDC(HWND h);
IMPORT int WINAPI ReleaseDC(HWND h, HDC dc);
IMPORT BOOL WINAPI DrawEdge(HDC dc, RECT *r, UINT edge, UINT flags);
IMPORT BOOL WINAPI DrawFocusRect(HDC dc, const RECT *r);
IMPORT int WINAPI FrameRect(HDC dc, const RECT *r, HBRUSH brush);
IMPORT int WINAPI DrawTextW(HDC dc, const WCHAR *text, int length, RECT *r, UINT format);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void * WINAPI MonitorFromWindow(HWND h, DWORD flags);
IMPORT void * WINAPI MonitorFromRect(const RECT *r, DWORD flags);
IMPORT BOOL WINAPI GetMonitorInfoW(void *monitor, MONITORINFO *info);
IMPORT BOOL WINAPI GetMonitorInfoA(void *monitor, MONITORINFO *info);
IMPORT BOOL WINAPI PeekMessageW(MSG *m, HWND h, UINT first, UINT last, UINT remove);
IMPORT BOOL WINAPI PeekMessageA(MSG *m, HWND h, UINT first, UINT last, UINT remove);
IMPORT HBRUSH WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI DeleteObject(void *object);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HICON WINAPI CreateIcon(HINSTANCE i, int width, int height, unsigned char planes, unsigned char bits, const unsigned char *and_bits, const unsigned char *xor_bits);
IMPORT void *WINAPI SelectObject(HDC dc, void *object);
IMPORT void *WINAPI CreateFontW(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strike_out, DWORD charset, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch_and_family, const WCHAR *face);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT HINSTANCE WINAPI GetModuleHandleW(const WCHAR *name);

static const WCHAR CLASS_NAME[] = {'s', 'a', 'k', 'e', 'x', '6', '4', 'u', 's', 'e', 'r', 0};
static const WCHAR TITLE[] = {'w', 'i', 'n', 0};

/* 0x402 と WM_TIMER は、届いた値を覚える。 */
static WPARAM sent_wparam;
static LPARAM sent_lparam;

IMPORT BOOL WINAPI SetPropA(HWND window, const char *name, HANDLE data);
IMPORT BOOL WINAPI SetPropW(HWND window, const WCHAR *name, HANDLE data);
IMPORT HANDLE WINAPI GetPropA(HWND window, const char *name);
IMPORT HANDLE WINAPI GetPropW(HWND window, const WCHAR *name);
IMPORT HANDLE WINAPI RemovePropA(HWND window, const char *name);
IMPORT HANDLE WINAPI RemovePropW(HWND window, const WCHAR *name);
typedef BOOL (WINAPI *PROPENUMPROCA)(HWND window, const char *name, HANDLE data);
typedef BOOL (WINAPI *PROPENUMPROCW)(HWND window, const WCHAR *name, HANDLE data);
typedef BOOL (WINAPI *PROPENUMPROCEXA)(HWND window, const char *name, HANDLE data, LPARAM param);
typedef BOOL (WINAPI *PROPENUMPROCEXW)(HWND window, const WCHAR *name, HANDLE data, LPARAM param);
IMPORT int WINAPI EnumPropsA(HWND window, PROPENUMPROCA proc);
IMPORT int WINAPI EnumPropsW(HWND window, PROPENUMPROCW proc);
IMPORT int WINAPI EnumPropsExA(HWND window, PROPENUMPROCEXA proc, LPARAM param);
IMPORT int WINAPI EnumPropsExW(HWND window, PROPENUMPROCEXW proc, LPARAM param);

static LRESULT WINAPI procedure(HWND h, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == 0x402 || message == 0x113) {
        sent_wparam = wparam;
        sent_lparam = lparam;
        return 5;
    }
    return DefWindowProcW(h, message, wparam, lparam);
}

static HWND window;

static WPARAM timer_number;

static void WINAPI timer_procedure(HWND h, UINT message, WPARAM number, DWORD time) {
    (void)h;
    (void)message;
    (void)time;
    timer_number = number;
}

/* タイマの番号は 64 ビットのまま、メッセージ、ウィンドウの手続き、TIMERPROC に届く。 */
static void timers(void) {
    MSG message;
    void *number = (void *)0x100000007ull;
    line("timer_set", SetTimer(window, number, 10, NULL) == number);
    line("timer_got", GetMessageW(&message, window, 0x113, 0x113));
    line("timer_wparam_high", (DWORD)((unsigned long long)message.wparam >> 32));
    line("timer_wparam_low", (DWORD)message.wparam);
    DispatchMessageW(&message);
    line("timer_sent_high", (DWORD)((unsigned long long)sent_wparam >> 32));
    line("timer_sent_low", (DWORD)sent_wparam);
    line("timer_killed", KillTimer(window, number));
    line("timer_proc_set", SetTimer(window, number, 10, (void *)timer_procedure) == number);
    line("timer_proc_got", GetMessageW(&message, window, 0x113, 0x113));
    DispatchMessageW(&message);
    line("timer_proc_high", (DWORD)((unsigned long long)timer_number >> 32));
    line("timer_proc_low", (DWORD)timer_number);
    line("timer_proc_killed", KillTimer(window, number));
}

static void state(void) {
    char text[32];
    DWORD process = 0;
    WINDOWPLACEMENT placement = {0};
    line("enabled", IsWindowEnabled(window));
    line("disable", EnableWindow(window, 0));
    line("enabled_now", IsWindowEnabled(window));
    EnableWindow(window, 1);
    line("found", FindWindowW(CLASS_NAME, TITLE) == window);
    line("redraw", RedrawWindow(window, NULL, NULL, 0x485));
    line("visible", IsWindowVisible(window));
    line("show", ShowWindow(window, 5));
    line("visible_now", IsWindowVisible(window));
    line("show_async.null", ShowWindowAsync(NULL, 5));
    line("flash.null", FlashWindow(NULL, 1));
    {
        struct {
            UINT size;
            HWND hwnd;
            DWORD flags;
            UINT count;
            DWORD timeout;
        } flash = {sizeof(flash), NULL, 3, 1, 0};
        line("flash_ex.null_window", FlashWindowEx(&flash));
        flash.size = 4;
        line("flash_ex.size", FlashWindowEx(&flash));
    }
    line("copy_icon.null", CopyIcon(NULL) == NULL);
    line("draw_icon.null_dc", DrawIcon(NULL, 0, 0, NULL));
    line("update", UpdateWindow(window));
    line("iconic", IsIconic(window));
    line("zoomed", IsZoomed(window));
    line("top", BringWindowToTop(window));
    SetForegroundWindow(window);
    SetFocus(window);
    line("focus", GetFocus() == window);
    line("active", GetActiveWindow() == window);
    HWND front = GetForegroundWindow();
    line("foreground_window", front == NULL || IsWindow(front));
    line("capture_before", GetCapture() != NULL);
    SetCapture(window);
    line("captured", GetCapture() == window);
    line("release", ReleaseCapture());
    line("ancestor", GetAncestor(window, 2) == window);
    line("child", GetWindow(window, 5) != NULL);
    line("top_child", GetTopWindow(window) == GetWindow(window, 5));
    line("is_child", IsChild(window, window));
    line("popup", GetLastActivePopup(window) == window);
    line("class", (DWORD)GetClassNameA(NULL, text, 32));
    line("title", (DWORD)GetWindowTextA(NULL, text, 32));
    line("thread", GetWindowThreadProcessId(window, &process) == GetCurrentThreadId());
    placement.length = 44;
    line("placement", GetWindowPlacement(window, &placement));
    line("show_state", placement.show);
    line("moved", SetWindowPos(window, NULL, 10, 10, 320, 240, 0x14));
}

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};

/* 見せる前のウィンドウに、問うた置き場を SW_HIDE で置く。 */
static void placing(void) {
    WINDOWPLACEMENT placement = {0};
    placement.length = 44;
    line("placement_hidden", GetWindowPlacement(window, &placement));
    placement.show = 0;
    line("placed", SetWindowPlacement(window, &placement));
}

static void painting(void) {
    RECT r = {0, 0, 100, 80};
    HRGN region = CreateRectRgn(0, 0, 1, 1);
    HDC dc, memory;
    HBRUSH brush = CreateSolidBrush(0x00336699u);
    static const WCHAR word[] = {'a', 'b', 0};
    line("adjust", AdjustWindowRectEx(&r, 0x00cf0000u, 0, 0));
    line("adjusted_width", (DWORD)(r.right - r.left));
    ValidateRect(window, NULL);
    line("clean", (DWORD)GetUpdateRgn(window, region, 0));
    line("invalidate", InvalidateRect(window, NULL, 1));
    line("dirty", (DWORD)GetUpdateRgn(window, region, 0));
    line("scroll_window", ScrollWindow(window, 0, 8, NULL, NULL));
    dc = GetWindowDC(window);
    r.left = r.top = 4;
    r.right = r.bottom = 40;
    line("edge", DrawEdge(dc, &r, 5, 15));
    line("focus_rect", DrawFocusRect(dc, &r));
    line("frame", FrameRect(dc, &r, brush) != 0);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, GOTHIC));
    line("text_height", DrawTextW(memory, word, 2, &r, 0x540) > 0);
    DeleteDC(memory);
    ReleaseDC(window, dc);
    DeleteObject(brush);
    DeleteObject(region);
}

static void scrolling(void) {
    SCROLLINFO info = {sizeof(SCROLLINFO), 0x17, 0, 100, 10, 20, 0};
    int low = 0, high = 0;
    line("set_info", (DWORD)SetScrollInfo(window, 1, &info, 1));
    info.pos = 0;
    line("get_info", GetScrollInfo(window, 1, &info));
    line("info_pos", (DWORD)info.pos);
    line("set_pos", (DWORD)SetScrollPos(window, 1, 30, 1));
    line("get_pos", (DWORD)GetScrollPos(window, 1));
    line("set_range", SetScrollRange(window, 1, 5, 50, 1));
    line("get_range", GetScrollRange(window, 1, &low, &high));
    line("range", ((DWORD)low << 8) | (DWORD)high);
    line("hide_bar", ShowScrollBar(window, 1, 0));
}

static void keys(void) {
    unsigned char state_table[256];
    unsigned short chars[2] = {0, 0};
    line("caret", CreateCaret(window, NULL, 2, 16));
    line("caret_show", ShowCaret(window));
    line("caret_at", SetCaretPos(3, 4));
    line("caret_hide", HideCaret(window));
    line("caret_gone", DestroyCaret());
    line("key_state", (DWORD)(unsigned short)GetKeyState(0x41));
    line("keyboard", GetKeyboardState(state_table));
    line("layout", GetKeyboardLayout(0) != NULL);
    line("scan", MapVirtualKeyW(0x41, 0));
    line("to_ascii", (DWORD)ToAscii(0x41, 0x1e, state_table, chars, 0));
    line("char", chars[0]);
    line("alpha", IsCharAlphaW('a') * 2 + IsCharAlphaW('1'));
    line("alpha_a", IsCharAlphaA('a') * 2 + IsCharAlphaA('1'));
    line("alnum", IsCharAlphaNumericA('1') * 2 + IsCharAlphaNumericW('_'));
    line("upper", IsCharUpperA('A') * 8 + IsCharUpperW('a') * 4 + IsCharLowerA('a') * 2 + IsCharLowerW('A'));
    RECT first, second, out;
    line("set_rect", SetRect(&first, 1, 2, 30, 40));
    line("copy_rect", CopyRect(&second, &first));
    line("copied_bottom", second.bottom);
    SetRect(&second, 10, 0, 50, 20);
    line("union_rect", UnionRect(&out, &first, &second));
    line("union_right", out.right);
    line("subtract_rect", SubtractRect(&out, &first, &second));
    line("subtract_bottom", out.bottom);
    line("rect_empty", IsRectEmpty(&out));
    line("double_click", GetDoubleClickTime());
    line("caret_blink", GetCaretBlinkTime());
}

static void messages(void) {
    MSG message;
    ACCEL accel = {1, 'B', 77};
    HACCEL table = CreateAcceleratorTableW(&accel, 1);
    while (PeekMessageW(&message, NULL, 0, 0, 1)) {
        DispatchMessageW(&message);
    }
    /* A 版: スレッドへのメッセージだけの選び方は、投函したものを返し、空が続いた後の投函も返す。 */
    PostMessageW(NULL, 0x403, 5, 0);
    line("peek_a", PeekMessageA(&message, (HWND)-1, 0, 0, 1));
    line("peek_a_message", message.message);
    line("peek_a_empty", PeekMessageA(&message, (HWND)-1, 0, 0, 1));
    line("peek_a_empty_again", PeekMessageA(&message, (HWND)-1, 0, 0, 1));
    PostMessageW(NULL, 0x404, 6, 0);
    line("peek_a_after", PeekMessageA(&message, (HWND)-1, 0, 0, 1));
    line("peek_a_after_message", message.message);
    PostMessageW(window, 0x400, 1, 0);
    line("got", GetMessageW(&message, window, 0x400, 0x400));
    line("got_message", message.message);
    line("got_time", GetMessageTime() == (LONG)message.time);
    line("got_pos", GetMessagePos() == ((DWORD)(message.pt.x & 0xffff) | ((DWORD)message.pt.y << 16)));
    line("got_extra", (DWORD)GetMessageExtraInfo());
    line("in_send", InSendMessage());
    message.message = 0x100;
    message.wparam = 'B';
    line("translated", (DWORD)TranslateAcceleratorW(window, table, &message));
    line("translated_a", (DWORD)TranslateAcceleratorA(window, table, &message));
    line("accel_gone", DestroyAcceleratorTable(table));
    table = CreateAcceleratorTableA(&accel, 1);
    ACCEL copied = {0, 0, 0};
    line("accel_copied_a", (DWORD)CopyAcceleratorTableA(table, &copied, 1));
    line("accel_key_a", copied.key);
    copied.command = 0;
    line("accel_copied_w", (DWORD)CopyAcceleratorTableW(table, &copied, 1));
    line("accel_cmd_w", copied.command);
    DestroyAcceleratorTable(table);
    /* 32 ビットに収まらない wParam と負の lParam は、投函して取り出すと全部の幅で戻る。 */
    PostMessageW(window, 0x401, (WPARAM)0x100000002ull, (LPARAM)-3);
    line("wide_got", GetMessageW(&message, window, 0x401, 0x401));
    line("wide_wparam_high", (DWORD)((unsigned long long)message.wparam >> 32));
    line("wide_wparam_low", (DWORD)message.wparam);
    line("wide_lparam_high", (DWORD)((unsigned long long)message.lparam >> 32));
    line("wide_lparam_low", (DWORD)message.lparam);
    /* 送るときも、全部の幅で手続きに届く。 */
    line("sent", (DWORD)SendMessageW(window, 0x402, (WPARAM)0x300000004ull, (LPARAM)0x500000006ull));
    line("sent_wparam_high", (DWORD)((unsigned long long)sent_wparam >> 32));
    line("sent_wparam_low", (DWORD)sent_wparam);
    line("sent_lparam_high", (DWORD)((unsigned long long)sent_lparam >> 32));
    line("sent_lparam_low", (DWORD)sent_lparam);
    /* 持ち主の定めるメッセージは、どの値でも既定の処理が 0 を返す。 */
    line("default_app", (DWORD)DefWindowProcW(window, 0x8001, (WPARAM)0x700000008ull, (LPARAM)0x90000000aull));
    /* 題名は、既定の処理が覚える。 */
    line("default_text", (DWORD)DefWindowProcW(window, 0x000c, 0, (LPARAM)TITLE));
    line("timer_gone", KillTimer(window, (void *)7));
    timers();
}

static void pictures(void) {
    static const unsigned char shape[16] = {0};
    HICON made;
    POINT at;
    HICON icon = LoadIconW(NULL, (const void *)32512);
    HCURSOR arrow = LoadCursorW(NULL, (const void *)32512);
    HDC dc = GetWindowDC(window);
    char text[16];
    WCHAR wide[16];
    line("icon", icon != NULL);
    line("cursor", arrow != NULL);
    line("cursor_pos", GetCursorPos(&at));
    SetCursor(arrow);
    {
        int hidden = ShowCursor(0);
        /* 最初の数は機械で 0 か -1 と違うので、差で書く (guest/showcursor.c と同じ)。 */
        line("cursor_shown_again", (DWORD)(ShowCursor(1) - hidden));
    }
    made = CreateIcon(GetModuleHandleW(NULL), 8, 8, 1, 1, shape, shape);
    line("draw_icon", DrawIconEx(dc, 1, 1, made, 8, 8, 0, NULL, 3));
    line("destroy_icon", DestroyIcon(made));
    line("destroy_shared_icon", DestroyIcon(icon));
    line("destroy_shared_cursor", DestroyCursor(arrow));
    line("menu_resource", LoadMenuW(GetModuleHandleW(NULL), (const void *)1) != NULL);
    line("string_a", (DWORD)LoadStringA(GetModuleHandleW(NULL), 1, text, 16));
    line("string_w", (DWORD)LoadStringW(GetModuleHandleW(NULL), 1, wide, 16));
    ReleaseDC(window, dc);
}

static void menus(void) {
    HMENU menu = CreateMenu();
    line("append", AppendMenuA(menu, 0, (void *)1, "File"));
    line("insert", InsertMenuA(menu, 1, 0, (void *)2, "Edit"));
    line("modify", ModifyMenuA(menu, 2, 0, (void *)3, "View"));
    line("item_bitmaps", SetMenuItemBitmaps(menu, 0, 0x400, NULL, NULL));
    line("set_menu", SetMenu(window, menu));
    line("menu_back", GetMenu(window) == menu);
    line("menu_bar", DrawMenuBar(window));
    SetMenu(window, NULL);
    line("is_menu", IsMenu(menu));
    line("set_default", SetMenuDefaultItem(menu, 1, 1));
    line("get_default", GetMenuDefaultItem(menu, 1, 0));
    line("mark_size", (DWORD)GetMenuCheckMarkDimensions());
    DestroyMenu(menu);
}

static void clipboard(void) {
    static const WCHAR name[] = {'s', 'a', 'k', 'e', ' ', 'f', 'm', 't', 0};
    UINT format = RegisterClipboardFormatW(name);
    HWND next;
    line("format", format >= 0xc000);
    line("format_a", RegisterClipboardFormatA("SAKE FMT") == format);
    line("message_a", RegisterWindowMessageA("Sake Fmt") == format);
    line("message_w", RegisterWindowMessageW(name) == format);
    line("message_empty", RegisterWindowMessageA(""));
    line("listen", AddClipboardFormatListener(window));
    line("unlisten", RemoveClipboardFormatListener(window));
    next = SetClipboardViewer(window);
    line("unchain", ChangeClipboardChain(window, next) != 2);
    line("open", OpenClipboard(window));
    line("empty", EmptyClipboard());
    line("set_late", SetClipboardData(format, NULL) != NULL);
    line("available", IsClipboardFormatAvailable(13));
    line("data", GetClipboardData(13) != NULL);
    line("close", CloseClipboard());
}

static void station(void) {
    void *station = GetProcessWindowStation();
    void *desktop = GetThreadDesktop(GetCurrentThreadId());
    char kind[32];
    WCHAR wide[32];
    DWORD needed = 0;
    line("station_same", station != NULL && GetProcessWindowStation() == station);
    line("desktop_same", desktop != NULL && GetThreadDesktop(GetCurrentThreadId()) == desktop);
    line("type_a", GetUserObjectInformationA(station, 3, kind, sizeof(kind), &needed));
    line("type_a_size", needed);
    line("type_a_first", kind[0]);
    line("type_w", GetUserObjectInformationW(desktop, 3, wide, sizeof(wide), &needed));
    line("type_w_size", needed);
    line("type_w_first", wide[0]);
    line("type_short", GetUserObjectInformationA(station, 3, kind, 4, &needed));
    line("type_short_size", needed);
}

static void identity(void) {
    DWORD info[15] = {60};
    HWND narrow = CreateWindowExA(0, "STATIC", "narrow", 0x40000000u, 0, 0, 10, 10, window, NULL, GetModuleHandleW(NULL), NULL);
    char text[32];
    WCHAR wide[32];
    line("window_info", GetWindowInfo(window, info));
    line("window_info_borders", info[12]);
    line("window_info_version", info[14] >> 16);
    line("real_class_a", RealGetWindowClassA(narrow, text, 32) != 0);
    line("real_class_cut", RealGetWindowClassA(narrow, text, 3));
    line("real_class_w", RealGetWindowClassW(narrow, wide, 32) != 0);
    line("real_class_w_short", RealGetWindowClassW(narrow, wide, 1));
    DestroyWindow(narrow);
}

static void monitors(void) {
    MONITORINFO info = {sizeof(MONITORINFO), {0}, {0}, 0};
    RECT r = {0, 0, 10, 10};
    void *monitor = MonitorFromWindow(window, 2);
    line("monitor", monitor != NULL);
    line("same_monitor", MonitorFromRect(&r, 2) == monitor);
    line("monitor_info", GetMonitorInfoW(monitor, &info));
    line("monitor_info_a", GetMonitorInfoA(monitor, &info));
    line("primary", info.flags);
    line("face", GetSysColor(15));
    line("caption", GetSystemMetrics(4) > 0);
}

/* ほかの三つの登録の関数も、64 ビットの構造体を読む。 */
/* 一バイトの写し (大文字と小文字、OEM と ANSI)。 */
static void copies(void) {
    char text[4] = {'a', 'B', 'c', 0};
    char other[4] = {0, 0, 0, 0};
    WCHAR wide[4] = {'a', 'B', 'c', 0};
    line("char_upper_a", CharUpperA(text) == text && text[0] == 'A' && text[2] == 'C');
    line("char_lower_a", CharLowerA(text) == text && text[0] == 'a' && text[1] == 'b');
    line("char_upper_buff_a", CharUpperBuffA(text, 3));
    line("char_lower_buff_a", CharLowerBuffA(text, 3));
    line("char_upper_w", CharUpperW(wide) == wide && wide[0] == 'A' && wide[2] == 'C');
    line("char_lower_w", CharLowerW(wide) == wide && wide[0] == 'a' && wide[1] == 'b');
    line("char_upper_buff_w", CharUpperBuffW(wide, 3));
    line("char_lower_buff_w", CharLowerBuffW(wide, 3));
    line("oem_to_char", OemToCharA(text, other) && other[0] == 'a' && other[2] == 'c');
    line("char_to_oem", CharToOemA(text, other) && other[1] == 'b');
    line("oem_to_char_buff", OemToCharBuffA(text, other, 3) && other[2] == 'c');
    line("char_to_oem_buff", CharToOemBuffA(text, other, 3) && other[0] == 'a');
}

/* 米国の配列の関数。 */
static void layouts(void) {
    static unsigned char state[256];
    char name[9] = {0};
    char text[32] = {0};
    WCHAR wide[32] = {0};
    unsigned short chars[2] = {0, 0};
    void *list[1] = {NULL};
    void *layout = GetKeyboardLayout(0);
    line("layout_name", GetKeyboardLayoutNameA(name) && name[7] == '9');
    line("map_a", MapVirtualKeyA(0x41, 0));
    line("map_ex_a", MapVirtualKeyExA(0x41, 0, layout));
    line("map_ex_w", MapVirtualKeyExW(0x41, 2, layout));
    line("to_ascii_ex", (DWORD)ToAsciiEx(0x41, 0x1e, state, chars, 0, layout));
    line("to_unicode", (DWORD)ToUnicode(0x41, 0x1e, state, wide, 4, 0));
    line("to_unicode_char", wide[0]);
    line("to_unicode_ex", (DWORD)ToUnicodeEx(0x41, 0x1e, state, wide, 4, 0, layout));
    line("type", (DWORD)GetKeyboardType(2));
    line("vk_a", (DWORD)(unsigned short)VkKeyScanA('A'));
    line("vk_w", (DWORD)(unsigned short)VkKeyScanW('a'));
    line("vk_ex_a", (DWORD)(unsigned short)VkKeyScanExA('a', layout));
    line("vk_ex_w", (DWORD)(unsigned short)VkKeyScanExW('1', layout));
    line("name_a", (DWORD)GetKeyNameTextA(0x001e0000, text, 32));
    line("name_a_char", (DWORD)text[0]);
    line("name_w", (DWORD)GetKeyNameTextW(0x001c0000, wide, 32));
    line("name_w_char", wide[0]);
    line("list", (DWORD)GetKeyboardLayoutList(1, list));
    line("list_value", list[0] == layout);
    line("activate", ActivateKeyboardLayout(layout, 0) == layout);
}

/* ウィンドウのプロパティ。 */
static DWORD walked;

static BOOL WINAPI walk_a(HWND h, const char *name, HANDLE data) {
    (void)h;
    if ((QWORD)name < 0x10000) {
        return TRUE;
    }
    walked = walked * 16 + (DWORD)(QWORD)data + (name[0] == 'o' ? 1 : 0);
    return TRUE;
}

static BOOL WINAPI walk_w(HWND h, const WCHAR *name, HANDLE data) {
    (void)h;
    if ((QWORD)name < 0x10000) {
        return TRUE;
    }
    walked = walked * 16 + (DWORD)(QWORD)data + (name[0] == 't' ? 1 : 0);
    return TRUE;
}

static BOOL WINAPI walk_ex_a(HWND h, const char *name, HANDLE data, LPARAM param) {
    (void)h;
    if ((QWORD)name < 0x10000) {
        return TRUE;
    }
    walked = walked * 16 + (DWORD)(QWORD)data + (param == 0x100000003LL ? 1 : 0);
    return FALSE;
}

static BOOL WINAPI walk_ex_w(HWND h, const WCHAR *name, HANDLE data, LPARAM param) {
    (void)h;
    if ((QWORD)name < 0x10000) {
        return TRUE;
    }
    walked = walked * 16 + (DWORD)(QWORD)data + (param == 0x100000003LL ? 1 : 0);
    return TRUE;
}

/* 題名の読み書き。W 版の関数で登録したクラスのウィンドウと、A 版のシステムのコントロール。 */
static void titles(void) {
    static const WCHAR wide[] = {'w', 'i', 'd', 'e', 0};
    char narrow_text[16];
    WCHAR wide_text[16];
    HWND own = CreateWindowExW(0, CLASS_NAME, TITLE, 0x00cf0000u, 0, 0, 100, 100, NULL, NULL, GetModuleHandleW(NULL), NULL);
    HWND label = CreateWindowExA(0, "STATIC", "first", 0x40000000u, 0, 0, 10, 10, own, NULL, GetModuleHandleW(NULL), NULL);
    line("unicode_w", IsWindowUnicode(own));
    line("unicode_a", IsWindowUnicode(label));
    line("length_a", GetWindowTextLengthA(label));
    line("set_a", SetWindowTextA(label, "second"));
    line("get_a", GetWindowTextA(label, narrow_text, 16));
    line("got_a", narrow_text[0] == 's' && narrow_text[5] == 'd' && narrow_text[6] == 0);
    line("cut_a", GetWindowTextA(label, narrow_text, 4));
    line("set_w", SetWindowTextW(own, wide));
    line("length_w", GetWindowTextLengthW(own));
    line("get_w", GetWindowTextW(own, wide_text, 16));
    line("got_w", wide_text[0] == 'w' && wide_text[3] == 'e' && wide_text[4] == 0);
    line("gone_a", GetWindowTextA(NULL, narrow_text, 16));
    DestroyWindow(own);
}

static void properties(void) {
    HWND own = CreateWindowExW(0, CLASS_NAME, TITLE, 0x00cf0000u, 0, 0, 100, 100, NULL, NULL, GetModuleHandleW(NULL), NULL);
    static const WCHAR two[] = {'t', 'w', 'o', 0};
    line("set_prop_a", SetPropA(own, "one", (HANDLE)2));
    line("set_prop_w", SetPropW(own, two, (HANDLE)4));
    line("get_prop_a", (DWORD)(QWORD)GetPropA(own, "ONE"));
    line("get_prop_w", (DWORD)(QWORD)GetPropW(own, two));
    walked = 0;
    line("enum_a", (DWORD)EnumPropsA(own, walk_a));
    line("walked_a", walked);
    walked = 0;
    line("enum_w", (DWORD)EnumPropsW(own, walk_w));
    line("walked_w", walked);
    walked = 0;
    line("enum_ex_a", (DWORD)EnumPropsExA(own, walk_ex_a, 0x100000003LL));
    line("walked_ex_a", walked);
    walked = 0;
    line("enum_ex_w", (DWORD)EnumPropsExW(own, walk_ex_w, 0x100000003LL));
    line("walked_ex_w", walked);
    line("remove_prop_a", (DWORD)(QWORD)RemovePropA(own, "one"));
    line("remove_prop_w", (DWORD)(QWORD)RemovePropW(own, two));
    line("gone", GetPropA(own, "one") == NULL);
    DestroyWindow(own);
}

static void classes(HINSTANCE instance) {
    static const WCHAR wide_name[] = {'s', 'a', 'k', 'e', '_', 'w', 0};
    WNDCLASSW w = {0};
    WNDCLASSA a = {0};
    WNDCLASSEXA ex = {0};
    w.instance = a.instance = ex.instance = instance;
    w.proc = a.proc = ex.proc = procedure;
    w.class_name = wide_name;
    a.class_name = "sake_a";
    ex.class_name = "sake_exa";
    ex.size = sizeof(ex);
    line("class_w", RegisterClassW(&w) != 0);
    line("class_a", RegisterClassA(&a) != 0);
    line("class_exa", RegisterClassExA(&ex) != 0);
}

void entry(void) {
    WNDCLASSEXW cls = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    cls.size = sizeof(cls);
    cls.instance = GetModuleHandleW(NULL);
    cls.proc = procedure;
    cls.class_name = CLASS_NAME;
    line("class_atom", RegisterClassExW(&cls) != 0);
    classes(cls.instance);
    window = CreateWindowExW(0, CLASS_NAME, TITLE, 0x00cf0000u, 10, 10, 320, 240, NULL, NULL, cls.instance, NULL);
    line("window", window != NULL);
    placing();
    painting();
    scrolling();
    state();
    identity();
    keys();
    messages();
    pictures();
    menus();
    clipboard();
    monitors();
    station();
    copies();
    layouts();
    properties();
    titles();
    DestroyWindow(window);
    ExitProcess(42);
}

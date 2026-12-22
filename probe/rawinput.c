/*
 * 生の入力・装置の知らせ・タッチ・カーソルの下のウィンドウの user32 の関数の縦断シナリオ (体験版 35b2 の Unity が使う)。
 *
 * - GetRawInputDeviceList の数だけの問い合わせ、足りない配列、違う大きさ、NULL。装置の数と種類は機械で違うので書かない。
 * - RegisterRawInputDevices の受ける組と拒む組、GetRegisteredRawInputDevices、無いハンドルの GetRawInputData。
 * - RegisterDeviceNotificationW の受け手と旗、UnregisterDeviceNotification。
 * - RegisterTouchWindow・IsTouchWindow・UnregisterTouchWindow。
 * - GetMessageExtraInfo・SetMessageExtraInfo・GetQueueStatus・ValidateRect・WindowFromPoint・GetCursorInfo。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct { HANDLE device; DWORD type; } DEVICE;
typedef struct { unsigned short page, usage; DWORD flags; HWND target; } RAWDEVICE;
typedef struct { DWORD size, flags; HANDLE cursor; POINT at; } CURSORINFO;
typedef struct { DWORD size, type, reserved; unsigned char class_guid[16]; unsigned short name[2]; } NOTIFY;

IMPORT UINT WINAPI GetRawInputDeviceList(DEVICE *list, UINT *count, UINT size);
IMPORT BOOL WINAPI RegisterRawInputDevices(const RAWDEVICE *devices, UINT count, UINT size);
IMPORT UINT WINAPI GetRegisteredRawInputDevices(RAWDEVICE *devices, UINT *count, UINT size);
IMPORT UINT WINAPI GetRawInputData(HANDLE input, UINT command, void *data, UINT *size, UINT header);
IMPORT HANDLE WINAPI RegisterDeviceNotificationW(HANDLE to, void *filter, DWORD flags);
IMPORT BOOL WINAPI UnregisterDeviceNotification(HANDLE notification);
IMPORT BOOL WINAPI RegisterTouchWindow(HWND window, DWORD flags);
IMPORT BOOL WINAPI UnregisterTouchWindow(HWND window);
IMPORT BOOL WINAPI IsTouchWindow(HWND window, DWORD *flags);
IMPORT LPARAM WINAPI GetMessageExtraInfo(void);
IMPORT LPARAM WINAPI SetMessageExtraInfo(LPARAM value);
IMPORT DWORD WINAPI GetQueueStatus(UINT flags);
IMPORT BOOL WINAPI ValidateRect(HWND window, const RECT *rect);
IMPORT BOOL WINAPI InvalidateRect(HWND window, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI GetUpdateRect(HWND window, RECT *rect, BOOL erase);
IMPORT HWND WINAPI WindowFromPoint(POINT point);
IMPORT BOOL WINAPI GetCursorInfo(CURSORINFO *info);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);
IMPORT BOOL WINAPI ShowWindow(HWND window, int how);
IMPORT BOOL WINAPI SetWindowPos(HWND window, HWND after, int x, int y, int cx, int cy, UINT flags);

static DWORD many[1024];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static LRESULT CALLBACK proc(HWND window, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(window, msg, wparam, lparam);
}

static void list(void) {
    DEVICE *devices = (DEVICE *)many;
    UINT count = 77, all, i, unknown = 0;
    SetLastError(1234u);
    result("list.count", GetRawInputDeviceList(NULL, &count, 8));
    all = count;
    line("  some", all != 0);
    count = 77;
    result("list.size", GetRawInputDeviceList(NULL, &count, 7));
    line("  count", count);
    result("list.null", GetRawInputDeviceList(devices, NULL, 8));
    result("list.null.both", GetRawInputDeviceList(NULL, NULL, 8));
    count = 0;
    result("list.short", GetRawInputDeviceList(devices, &count, 8));
    line("  all", count == all);
    count = 500;
    i = GetRawInputDeviceList(devices, &count, 8);
    result("list.full", i == all);
    line("  count", count);
    for (i = 0; i < all; i++) {
        unknown |= devices[i].type > 2 || !devices[i].device;
    }
    line("  unknown", unknown);
}

static void raw(const char *name, unsigned short page, unsigned short usage, DWORD flags, HWND target, UINT count, UINT size) {
    RAWDEVICE device;
    device.page = page;
    device.usage = usage;
    device.flags = flags;
    device.target = target;
    result(name, (DWORD)RegisterRawInputDevices(&device, count, size));
}

static void registered(HWND window) {
    RAWDEVICE devices[8];
    UINT count = 77, i, got;
    result("  registered.count", GetRegisteredRawInputDevices(NULL, &count, 12));
    line("    count", count);
    count = 8;
    got = GetRegisteredRawInputDevices(devices, &count, 12);
    result("  registered", got);
    for (i = 0; i < got && i < 8; i++) {
        line("    usage", devices[i].usage | ((DWORD)devices[i].page << 16));
        line("    flags", devices[i].flags);
        line("    target", devices[i].target == window ? 1 : devices[i].target ? 2 : 0);
    }
}

static void input(HWND window) {
    UINT size = 77;
    raw("raw.mouse", 1, 2, 0, NULL, 1, 12);
    registered(window);
    raw("raw.mouse.window", 1, 2, 0, window, 1, 12);
    registered(window);
    raw("raw.keyboard", 1, 6, 0, window, 1, 12);
    raw("raw.joystick", 1, 4, 0, window, 1, 12);
    raw("raw.pad", 1, 5, 0x2100u, window, 1, 12);
    registered(window);
    raw("raw.sink.null", 1, 2, 0x100u, NULL, 1, 12);
    raw("raw.nolegacy", 1, 5, 0x30u, window, 1, 12);
    raw("raw.remove.window", 1, 2, 1, window, 1, 12);
    raw("raw.remove", 1, 2, 1, NULL, 1, 12);
    raw("raw.remove.again", 1, 2, 1, NULL, 1, 12);
    raw("raw.page0", 0, 2, 0, NULL, 1, 12);
    raw("raw.usage0", 1, 0, 0, NULL, 1, 12);
    raw("raw.page.only", 1, 0, 0x20u, NULL, 1, 12);
    raw("raw.page.only.remove", 1, 0, 0x21u, NULL, 1, 12);
    raw("raw.flags", 1, 2, 0x8000u, NULL, 1, 12);
    raw("raw.count0", 1, 2, 0, NULL, 0, 12);
    raw("raw.size", 1, 2, 0, NULL, 1, 11);
    raw("raw.window", 1, 2, 0, (HWND)4, 1, 12);
    result("raw.null", (DWORD)RegisterRawInputDevices(NULL, 1, 12));
    registered(window);
    raw("raw.keyboard.remove", 1, 6, 1, NULL, 1, 12);
    raw("raw.joystick.remove", 1, 4, 1, NULL, 1, 12);
    raw("raw.pad.remove", 1, 5, 1, NULL, 1, 12);
    registered(window);
    result("data.none", GetRawInputData((HANDLE)4, 0x10000003u, NULL, &size, 16));
    line("  size", size);
    result("data.header", GetRawInputData((HANDLE)4, 0x10000003u, NULL, &size, 15));
    result("data.command", GetRawInputData((HANDLE)4, 1, NULL, &size, 16));
}

static void devices(HWND window) {
    static const unsigned char hid[16] = {0xB2, 0x55, 0x1E, 0x4D, 0x6F, 0xF1, 0xCF, 0x11, 0x88, 0xCB, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30};
    NOTIFY filter;
    HANDLE one, two;
    UINT i;
    for (i = 0; i < sizeof filter; i++) {
        ((unsigned char *)&filter)[i] = 0;
    }
    filter.size = sizeof filter;
    filter.type = 5;
    for (i = 0; i < 16; i++) {
        filter.class_guid[i] = hid[i];
    }
    one = RegisterDeviceNotificationW(window, &filter, 0);
    result("notify.class", one != NULL);
    two = RegisterDeviceNotificationW(window, &filter, 4);
    result("notify.all", two != NULL);
    line("  other", one != two);
    result("notify.remove", (DWORD)UnregisterDeviceNotification(two));
    result("notify.remove.one", (DWORD)UnregisterDeviceNotification(one));
    result("notify.remove.null", (DWORD)UnregisterDeviceNotification(NULL));
    result("notify.window.null", RegisterDeviceNotificationW(NULL, &filter, 0) != NULL);
    result("notify.window.bad", RegisterDeviceNotificationW((HANDLE)4, &filter, 0) != NULL);
    result("notify.filter.null", RegisterDeviceNotificationW(window, NULL, 0) != NULL);
    filter.size = 4;
    result("notify.size", RegisterDeviceNotificationW(window, &filter, 0) != NULL);
    filter.size = 28;
    one = RegisterDeviceNotificationW(window, &filter, 0);
    result("notify.size28", one != NULL);
    if (one) {
        UnregisterDeviceNotification(one);
    }
    SetLastError(1234u);
    filter.size = sizeof filter;
    filter.type = 77;
    result("notify.type", RegisterDeviceNotificationW(window, &filter, 0) != NULL);
    filter.type = 5;
    result("notify.flags", RegisterDeviceNotificationW(window, &filter, 8) != NULL);
}

static void touch(HWND window) {
    DWORD flags = 77;
    result("touch.is.before", (DWORD)IsTouchWindow(window, &flags));
    line("  flags", flags);
    result("touch.remove.before", (DWORD)UnregisterTouchWindow(window));
    result("touch", (DWORD)RegisterTouchWindow(window, 0));
    result("touch.is", (DWORD)IsTouchWindow(window, &flags));
    line("  flags", flags);
    result("touch.again", (DWORD)RegisterTouchWindow(window, 2));
    result("touch.is", (DWORD)IsTouchWindow(window, &flags));
    line("  flags", flags);
    result("touch.flags", (DWORD)RegisterTouchWindow(window, 4));
    result("touch.remove", (DWORD)UnregisterTouchWindow(window));
    result("touch.null", (DWORD)RegisterTouchWindow(NULL, 0));
    result("touch.bad", (DWORD)RegisterTouchWindow((HWND)4, 0));
}

static void updated(HWND window) {
    RECT rect;
    DWORD some = (DWORD)GetUpdateRect(window, &rect, FALSE);
    result("  update", some);
    line("    left", (DWORD)rect.left);
    line("    top", (DWORD)rect.top);
    line("    right", (DWORD)rect.right);
    line("    bottom", (DWORD)rect.bottom);
}

static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SetLastError(1234u);
}

static void windows(HWND window) {
    RECT rect;
    POINT at;
    CURSORINFO info;
    rect.left = 5;
    rect.top = 5;
    rect.right = 20;
    rect.bottom = 400;
    result("validate.hidden", (DWORD)ValidateRect(window, NULL));
    at.x = 30;
    at.y = 40;
    result("from.hidden", WindowFromPoint(at) == window);
    SetWindowPos(window, (HWND)-1, 20, 30, 50, 60, 0x50);
    pump();
    result("validate.clean", (DWORD)ValidateRect(window, NULL));
    InvalidateRect(window, NULL, TRUE);
    SetLastError(1234u);
    updated(window);
    result("validate.part", (DWORD)ValidateRect(window, &rect));
    updated(window);
    result("validate.all", (DWORD)ValidateRect(window, NULL));
    updated(window);
    result("validate.bad", (DWORD)ValidateRect((HWND)4, NULL));
    result("from.inside", WindowFromPoint(at) == window);
    at.x = 20;
    at.y = 30;
    result("from.corner", WindowFromPoint(at) == window);
    at.x = 69;
    at.y = 89;
    result("from.last", WindowFromPoint(at) == window);
    at.x = 70;
    result("from.right", WindowFromPoint(at) == window);
    at.x = -30000;
    result("from.outside", (DWORD)WindowFromPoint(at));
    info.size = 20;
    info.flags = 77;
    result("cursor", (DWORD)GetCursorInfo(&info));
    GetCursorPos(&at);
    line("  here", info.at.x == at.x && info.at.y == at.y);
    line("  size", info.size);
    info.size = 19;
    SetLastError(1234u);
    result("cursor.size", (DWORD)GetCursorInfo(&info));
    result("cursor.null", (DWORD)GetCursorInfo(NULL));
}

static void queue(HWND window) {
    MSG msg;
    result("extra", (DWORD)GetMessageExtraInfo());
    result("extra.set", (DWORD)SetMessageExtraInfo(0x1234));
    result("extra.now", (DWORD)GetMessageExtraInfo());
    PostMessageA(window, WM_APP, 1, 2);
    SetLastError(1234u);
    result("queue.posted", GetQueueStatus(0x0008u));
    result("queue.posted.again", GetQueueStatus(0x0008u));
    result("queue.other", GetQueueStatus(0x0001u) & 0xFFFFu);
    result("queue.bad", GetQueueStatus(0x8000u));
    while (PeekMessageA(&msg, window, WM_APP, WM_APP, PM_REMOVE)) {
    }
    SetLastError(1234u);
    result("extra.after", (DWORD)GetMessageExtraInfo());
    result("queue.empty", GetQueueStatus(0x0008u) & 0x00080000u);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rawinput: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeRawInput";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeRawInput", "raw", WS_POPUP, 20, 30, 50, 60, NULL, NULL, wc.instance, NULL);
    pump();
    list();
    input(window);
    devices(window);
    touch(window);
    queue(window);
    windows(window);
    DestroyWindow(window);
    put("rawinput: end\r\n");
    ExitProcess(42);
}

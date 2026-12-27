/*
 * ウィンドウの上の SysTabControl32 (comctl32 5.82、テーマ無し) を、SendInput の本物のマウスで押すと届くメッセージを問う
 * ゲスト。親の受けるメッセージと知らせ、タブの受けるメッセージ、取り出したタブ宛のメッセージを順に書く。
 */
#include "out.h"
#include "input.h"
#include "gdi.h"
#include "sakedlg.h"

#define QUIET 40u

IMPORT void WINAPI InitCommonControls(void);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

#define WS_CHILD 0x40000000u
#define TCM_GETCURSEL 0x130Bu
#define TCM_GETITEMRECT 0x130Au
#define TCM_INSERTITEMA 0x1307u

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    const char *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEM;

typedef struct {
    HWND from;
    UINT id;
    UINT code;
} Notify;

static HWND window;
static HWND tab;
static LONG inner;
static BOOL logging;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static const char *who(HWND hwnd) {
    return hwnd == NULL ? "null" : hwnd == window ? "win" : hwnd == tab ? "tab" : "other";
}

/* 待つ時間や環境で変わるメッセージは書かない。 */
static BOOL wanted(UINT msg) {
    return msg == 0x0007u || msg == 0x0008u || msg == 0x0021u || msg == 0x004Eu || msg == 0x007Bu || msg == 0x0201u ||
           msg == 0x0202u || msg == 0x0210u || msg == 0x0215u;
}

static void note(const char *at, UINT msg, WPARAM wparam, LPARAM lparam) {
    put("  ");
    put(at);
    field("msg", msg);
    if (msg == 0x004Eu) {
        const Notify *notify = (const Notify *)lparam;
        field("code", notify->code);
        field("cursel", (DWORD)SendMessageA(tab, TCM_GETCURSEL, 0, 0));
    } else if (msg == 0x0021u || msg == 0x0007u || msg == 0x0008u || msg == 0x007Bu) {
        put(" wparam=");
        put(who((HWND)wparam));
    } else {
        field("wparam", wparam);
        field("lparam", (DWORD)lparam);
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && wanted(msg)) {
        note("win", msg, wparam, lparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK watched(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && wanted(msg)) {
        note("tab", msg, wparam, lparam);
    }
    return CallWindowProcA((void *)(size_t)inner, hwnd, msg, wparam, lparam);
}

static void pump(const char *name) {
    MSG msg;
    int idle = 0;
    put(name);
    put(":\r\n");
    while (idle < 3) {
        if (!PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            idle++;
            Sleep(QUIET);
            continue;
        }
        if (msg.message == 0x0201u || msg.message == 0x0202u) {
            put("  peek");
            field("msg", msg.message);
            put(" to=");
            put(who(msg.hwnd));
            field("lparam", (DWORD)msg.lparam);
            put("\r\n");
        }
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
    put("  now");
    field("cursel", (DWORD)SendMessageA(tab, TCM_GETCURSEL, 0, 0));
    put(" focus=");
    put(who(GetFocus()));
    put("\r\n");
}

static void mouse(DWORD flags) {
    static INPUT input;
    input.type = INPUT_MOUSE;
    input.u.mi.flags = flags;
    SendInput(1, &input, sizeof(INPUT));
}

static void click(const char *over, const char *down, const char *up, int x, int y) {
    POINT at;
    at.x = x;
    at.y = y;
    ClientToScreen(tab, &at);
    SetCursorPos(at.x, at.y);
    pump(over);
    mouse(MOUSEEVENTF_LEFTDOWN);
    pump(down);
    mouse(MOUSEEVENTF_LEFTUP);
    pump(up);
}

void entry(void) {
    static const char *const names[] = {"General", "Ab", "Advanced"};
    WNDCLASSA wc = {0};
    DWORD fonts = 0;
    HGDIOBJ font;
    int center_x[3];
    int center_y = 0;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tabinput: start\r\n");
    SetCursorPos(900, 700);
    InitCommonControls();
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeTabInput";
    RegisterClassA(&wc);
    window = CreateWindowExA(8, "SakeTabInput", "tabs", 0x00CF0000u, 40, 40, 300, 150, NULL, NULL, wc.instance, NULL);
    tab = CreateWindowExA(0, "SysTabControl32", "", WS_CHILD, 0, 0, 240, 80, window, (HMENU)7, wc.instance, NULL);
    SendMessageA(tab, 0x0030u, (WPARAM)font, 0);
    for (i = 0; i < 3; i++) {
        TCITEM item = {0};
        RECT r;
        item.mask = 1;
        item.text = names[i];
        SendMessageA(tab, TCM_INSERTITEMA, (WPARAM)i, (LPARAM)&item);
        SendMessageA(tab, TCM_GETITEMRECT, (WPARAM)i, (LPARAM)&r);
        center_x[i] = (r.left + r.right) / 2;
        center_y = (r.top + r.bottom) / 2;
    }
    ShowWindow(window, SW_SHOW);
    UpdateWindow(window);
    ShowWindow(tab, SW_SHOW);
    inner = SetWindowLongA(tab, -4, (LONG)(size_t)watched);
    pump("shown");
    logging = TRUE;
    click("over.third", "third.down", "third.up", center_x[2], center_y);
    click("over.same", "same.down", "same.up", center_x[2], center_y);
    click("over.body", "body.down", "body.up", 10, 60);
    logging = FALSE;
    put("tabinput: end\r\n");
    ExitProcess(42);
}

/*
 * TranslateAcceleratorA がメニューの知らせ (WM_INITMENU・WM_INITMENUPOPUP) と番号 (WM_COMMAND) を送った先の手続きが、その場でメニューやウィンドウを変えたとき、
 * 後に何を送るか。
 *
 * 場面の名前は <変えるところ>.<すること>.<番号> で、変えるところは init (WM_INITMENU)・popup (WM_INITMENUPOPUP)・command (WM_COMMAND)、番号は in (ポップアップの中の
 * 項目 20) か top (最上段の項目 10)。場面ごとに新しいウィンドウを作り、受けたメッセージと答えを書く。すること:
 * - gray・enable: 項目を灰色にする・灰色の項目を選べるようにする。shut: 項目のポップアップを灰色にする。
 * - delete: 項目を消す。replace: ウィンドウのメニューを、同じ番号の項目が別の位置にある別のメニューに替える。strip: ウィンドウのメニューを外す。
 * - insert: 項目のポップアップの前に別の項目を入れる (位置が変わる)。
 * - 変える関数の動くあいだに届いたメッセージの番号 (during) と、その答え (did) も書く。
 * - disable: ウィンドウを無効にする。capture: マウスを捕まえる。destroy: ウィンドウを壊す。
 */
#include "out.h"
#include "user.h"

typedef struct {
    unsigned char flags;
    unsigned short key;
    unsigned short command;
} ACCEL;

IMPORT HANDLE WINAPI CreateAcceleratorTableW(const ACCEL *rows, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);
IMPORT int WINAPI TranslateAcceleratorA(HWND hwnd, HANDLE table, MSG *msg);
IMPORT HANDLE WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetSubMenu(HANDLE menu, int position);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HANDLE menu);
IMPORT BOOL WINAPI EnableMenuItem(HANDLE menu, UINT item, UINT how);
IMPORT BOOL WINAPI DeleteMenu(HANDLE menu, UINT item, UINT how);
IMPORT BOOL WINAPI InsertMenuA(HANDLE menu, UINT before, UINT how, UINT id, LPCSTR text);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);

#define MARK 1234u
#define OVERLAPPED 0x00CF0000u
#define BY_POSITION 0x0400u

static const char *const deeds[] = {"gray", "enable", "shut", "delete", "replace", "strip", "insert", "disable", "capture", "destroy"};

static HINSTANCE instance;
static HANDLE bars[2];
static int recording;
static int acting;
static UINT moment;
static int deed;
static UINT chosen;

static void put_menu(HANDLE value) {
    char name[3] = {0, 0, 0};
    int bar;
    int i;
    for (bar = 0; bar < 2; bar++) {
        if (value == bars[bar]) {
            put(bar ? "other" : "bar");
            return;
        }
        for (i = 0; i < 4; i++) {
            if (value != NULL && value == GetSubMenu(bars[bar], i)) {
                name[0] = bar ? 'o' : 's';
                name[1] = (char)('0' + i);
                put(name);
                return;
            }
        }
    }
    put("unknown");
}

static void act(HWND hwnd) {
    DWORD answer = 0;
    acting = 1;
    switch (deed) {
    case 0:
        answer = (DWORD)EnableMenuItem(bars[0], chosen, 1);
        break;
    case 1:
        answer = (DWORD)EnableMenuItem(bars[0], chosen, 0);
        break;
    case 2:
        answer = (DWORD)EnableMenuItem(bars[0], 1, BY_POSITION | 1);
        break;
    case 3:
        answer = (DWORD)DeleteMenu(bars[0], chosen, 0);
        break;
    case 4:
        answer = (DWORD)SetMenu(hwnd, bars[1]);
        break;
    case 5:
        answer = (DWORD)SetMenu(hwnd, NULL);
        break;
    case 6:
        answer = (DWORD)InsertMenuA(bars[0], 0, BY_POSITION, 60, "First");
        break;
    case 7:
        answer = (DWORD)EnableWindow(hwnd, 0);
        break;
    case 8:
        answer = SetCapture(hwnd) == NULL;
        break;
    default:
        answer = (DWORD)DestroyWindow(hwnd);
        break;
    }
    acting = 0;
    put("  did=");
    put_hex(answer);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (acting) {
        put("  during msg=");
        put_hex(msg);
        put("\r\n");
    }
    if (recording && (msg == 0x0111u || msg == 0x0116u || msg == 0x0117u || msg == 0x0125u)) {
        put("  got msg=");
        put_hex(msg);
        put(" w=");
        if (msg == 0x0111u) {
            put_hex(wparam);
        } else {
            put_menu((HANDLE)wparam);
        }
        put(" l=");
        put_hex((DWORD)lparam);
        put("\r\n");
        if (msg == moment) {
            act(hwnd);
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void scene(const char *when, UINT at, int what, const char *where, UINT command) {
    ACCEL row;
    MSG msg;
    HWND hwnd;
    HANDLE table;
    int answer;
    DWORD error;
    row.flags = 1;
    row.key = 0x41;
    row.command = (unsigned short)command;
    table = CreateAcceleratorTableW(&row, 1);
    bars[0] = LoadMenuA(instance, "FIRSTBAR");
    bars[1] = LoadMenuA(instance, "SECONDBAR");
    hwnd = CreateWindowExA(0, "SakeAccelInit", "init", OVERLAPPED, 0, 0, 320, 240, NULL, bars[0], instance, NULL);
    if (what == 1) {
        EnableMenuItem(bars[0], command, 1);
    }
    put(when);
    put(".");
    put(deeds[what]);
    put(".");
    put(where);
    put("\r\n");
    msg.hwnd = hwnd;
    msg.message = 0x0100u;
    msg.wparam = 0x41;
    msg.lparam = 1;
    msg.time = 0;
    msg.pt.x = 0;
    msg.pt.y = 0;
    moment = at;
    deed = what;
    chosen = command;
    recording = 1;
    SetLastError(MARK);
    answer = TranslateAcceleratorA(hwnd, table, &msg);
    error = GetLastError();
    recording = 0;
    put("  ret=");
    put_hex((DWORD)answer);
    if (what == 7 || what == 8) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    ReleaseCapture();
    DestroyAcceleratorTable(table);
}

void entry(void) {
    static WNDCLASSA wc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = instance;
    wc.class_name = "SakeAccelInit";
    line("class", RegisterClassA(&wc) != 0);
    for (i = 0; i < 10; i++) {
        scene("init", 0x0116u, i, "in", 20);
        scene("init", 0x0116u, i, "top", 10);
        scene("popup", 0x0117u, i, "in", 20);
        scene("command", 0x0111u, i, "in", 20);
    }
    put("accelinit: exit\r\n");
    ExitProcess(42);
}

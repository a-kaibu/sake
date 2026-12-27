/*
 * ScrollBar クラスの子が親へ送るメッセージと、矢印・溝・つまみの押し下げで届く WM_VSCROLL (user32。Castle of the Winds)。
 *
 * 見える窓の子の縦の棒に、作る・見せる・SetScrollRange・SetScrollPos・無効にする・焦点と、WM_LBUTTONUP を投函してから送る
 * WM_LBUTTONDOWN (押し下げの輪は投函したメッセージで終わる) を順に行い、持ち主と棒に届くメッセージ (guest/winlog.h) と
 * WM_VSCROLL の引数を書く。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define SB_CTL 2

typedef unsigned short WORD;
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

/* DLGTEMPLATE (旧い形)。WORD の列で作り、項目は番地の 4 バイトの境界に置く。 */
static __attribute__((aligned(4))) WORD template_[1024];
static int used;

static void word(WORD value) {
    template_[used++] = value;
}

static void dword(DWORD value) {
    word((WORD)value);
    word((WORD)(value >> 16));
}

/* 300x200 単位の隠れたポップアップに ScrollBar の項目を置く。 */
static void begin_template(WORD count) {
    used = 0;
    dword(0x80000040u);
    dword(0);
    word(count);
    word(0);
    word(0);
    word(300);
    word(200);
    word(0);
    word(0);
    word(0);
    word(8);
    word(77);
    word(83);
    word(32);
    word(83);
    word(104);
    word(101);
    word(108);
    word(108);
    word(32);
    word(68);
    word(108);
    word(103);
    word(0);
}

static void add_item(DWORD style, int id) {
    if (used & 1) {
        word(0);
    }
    dword(style);
    dword(0);
    word(0);
    word(0);
    word(10);
    word(10);
    word((WORD)id);
    word(0xFFFF);
    word(0x0084);
    word(0);
    word(0);
}

typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static HWND bar;

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == 0x0115u || msg == 0x0114u)) {
        put_window(msg == 0x0115u ? "vscroll" : "hscroll", hwnd);
        put_value(" wparam", (DWORD)wparam);
        put_window(" bar", (HWND)lparam);
        put_value(" pos", (DWORD)GetScrollPos(bar, SB_CTL));
        put("\r\n");
        return 0;
    }
    if (logging && (msg == 0x0137u || msg == 0x0210u || msg == 0x0007u || msg == 0x0008u)) {
        put_value("msg", msg);
        put_window(" bar", (HWND)lparam);
        put("\r\n");
    }
    return 0;
}

/* (x, y) を押して離す。 */
static void press(const char *name, int x, int y) {
    LPARAM at = (LPARAM)((y << 16) | x);
    call_begin(name);
    PostMessageA(bar, 0x0202u, 0, at);
    call_end(name, (DWORD)SendMessageA(bar, 0x0201u, 1, at));
    drain();
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollmsg: start\r\n");
    begin_template(1);
    add_item(0x50010001u, 7);
    owner = CreateDialogIndirectParamA(module, template_, NULL, dialog_proc, 0);
    MoveWindow(owner, 40, 40, 320, 240, FALSE);
    bar = GetDlgItem(owner, 7);
    MoveWindow(bar, 10, 10, 17, 100, FALSE);
    name_next(0, "owner");
    watch(0, owner, "owner");
    watch(1, bar, "bar");
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("range");
    call_end("range", (DWORD)SetScrollRange(bar, SB_CTL, 0, 100, TRUE));
    drain();
    call_begin("pos");
    call_end("pos", (DWORD)SetScrollPos(bar, SB_CTL, 50, TRUE));
    drain();
    call_begin("quiet");
    call_end("quiet", (DWORD)SetScrollPos(bar, SB_CTL, 40, FALSE));
    drain();
    press("up", 8, 5);
    press("down", 8, 95);
    press("page_up", 8, 25);
    press("page_down", 8, 75);
    press("thumb", 8, 44);
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(bar, FALSE));
    drain();
    press("disabled", 8, 5);
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(bar, TRUE));
    drain();
    call_begin("focus");
    call_end("focus", SetFocus(bar) != NULL);
    drain();
    call_begin("blur");
    call_end("blur", SetFocus(owner) != NULL);
    drain();
    logging = 0;
    put("scrollmsg: end\r\n");
    ExitProcess(42);
}

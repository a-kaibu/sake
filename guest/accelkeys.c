/*
 * アクセラレータのキーの合い方と送り先の縦断シナリオ (user32 の TranslateAcceleratorA・TranslateAcceleratorW)。
 *
 * 隠れたウィンドウへ、作った MSG を渡す。スレッドのキーの状態は SetKeyboardState で作る。
 * - grid.*: 行の修飾 (FSHIFT・FCONTROL・FALT の 8 通り) と仮想キーか文字かの 16 通りの一行の表に、押している修飾の 8 通りで
 *   WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR・WM_SYSCHAR の 0x41 を渡し、合えば 1、合わなければ 0 (左の桁から修飾の番号の順)。
 * - side.*・toggled.*: 左の Shift だけ、切り替えの印だけを立てた状態。
 * - bits.*: 行の他の印、行とメッセージの上位のビット。
 * - ansi.*: 0x80 以上の文字を、W で作った表に A と W の関数で渡す。
 * - to.*: ウィンドウの種類ごとに受けたメッセージ (無効・最小化・マウスを捕まえたとき・ウィンドウでない値)。
 * - sys.*: システムメニューの番号。システムメニューのあるウィンドウとないウィンドウ、メニューの行にも同じ番号があるとき。
 * - fresh.*: GetSystemMenu を一度も呼んでいないウィンドウの、知らせのメニューと後の GetSystemMenu のハンドル、二つ目のウィンドウの知らせのメニューと同じか。
 * - item.*: メニューの灰色と無効の項目、灰色と無効のポップアップの中の項目、番号 0 (ポップアップの中に区切りがある)。
 * メッセージのメニューのハンドルは名前 (bar・sub の番号・sys・それを持つ sysbar) で書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    unsigned char flags;
    unsigned short key;
    unsigned short command;
} ACCEL;

typedef int(WINAPI *TRANSLATE)(HWND, HANDLE, MSG *);

IMPORT HANDLE WINAPI CreateAcceleratorTableW(const ACCEL *rows, int count);
IMPORT BOOL WINAPI DestroyAcceleratorTable(HANDLE table);
IMPORT int WINAPI TranslateAcceleratorA(HWND hwnd, HANDLE table, MSG *msg);
IMPORT int WINAPI TranslateAcceleratorW(HWND hwnd, HANDLE table, MSG *msg);
IMPORT BOOL WINAPI SetKeyboardState(const unsigned char *state);
IMPORT HANDLE WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetMenu(HWND hwnd);
IMPORT HANDLE WINAPI GetSubMenu(HANDLE menu, int position);
IMPORT HANDLE WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT int WINAPI GetMenuItemCount(HANDLE menu);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HANDLE menu);
IMPORT BOOL WINAPI EnableMenuItem(HANDLE menu, UINT item, UINT how);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetCapture(HWND hwnd);
IMPORT BOOL WINAPI ReleaseCapture(void);

#define MARK 1234u
#define KEYDOWN 0x0100u
#define CHARACTER 0x0102u
#define SYSKEYDOWN 0x0104u
#define SYSCHAR 0x0106u
#define OVERLAPPED 0x00CF0000u

static int recording;
static DWORD received;
static HANDLE system_menu;
static HANDLE told[2];

static void put_menu(HWND hwnd, HANDLE value) {
    HANDLE bar = GetMenu(hwnd);
    char digit[2] = {0, 0};
    int i;
    if (value == system_menu) {
        put("sys");
        return;
    }
    if (system_menu != NULL && GetSubMenu(value, 0) == system_menu) {
        put("sysbar");
        return;
    }
    if (bar == NULL) {
        put("other");
        return;
    }
    if (value == bar) {
        put("bar");
        return;
    }
    for (i = 0; i < 7; i++) {
        if (value == GetSubMenu(bar, i)) {
            put("sub");
            digit[0] = (char)('0' + i);
            put(digit);
            return;
        }
    }
    put("other");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!recording) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    received++;
    if (msg == 0x0116u) {
        told[0] = (HANDLE)wparam;
    }
    if (msg == 0x0117u) {
        told[1] = (HANDLE)wparam;
    }
    if (recording == 2) {
        put("  got msg=");
        put_hex(msg);
        put(" w=");
        if (msg == 0x0116u || msg == 0x0117u || msg == 0x0125u) {
            put_menu(hwnd, (HANDLE)wparam);
        } else {
            put_hex(wparam);
        }
        put(" l=");
        put_hex((DWORD)lparam);
        put("\r\n");
    }
    return 0;
}

static HANDLE table_of(DWORD flags, DWORD key, DWORD command) {
    ACCEL row;
    row.flags = (unsigned char)flags;
    row.key = (unsigned short)key;
    row.command = (unsigned short)command;
    return CreateAcceleratorTableW(&row, 1);
}

static int give(TRANSLATE call, HWND hwnd, HANDLE table, UINT message, WPARAM wparam) {
    MSG msg;
    msg.hwnd = hwnd;
    msg.message = message;
    msg.wparam = wparam;
    msg.lparam = 1;
    msg.time = 0;
    msg.pt.x = 0;
    msg.pt.y = 0;
    SetLastError(MARK);
    return call(hwnd, table, &msg);
}

static void hold(int which) {
    static unsigned char state[256];
    state[0x10] = which & 1 ? 0x80 : 0;
    state[0x11] = which & 2 ? 0x80 : 0;
    state[0x12] = which & 4 ? 0x80 : 0;
    state[0xA0] = which & 8 ? 0x80 : 0;
    if (which & 16) {
        state[0x10] = 1;
    }
    SetKeyboardState(state);
}

static const UINT messages[] = {KEYDOWN, SYSKEYDOWN, CHARACTER, SYSCHAR};
static const char *const names[] = {"keydown", "syskeydown", "char", "syschar"};

static void grid(HWND hwnd) {
    char hits[9];
    HANDLE table;
    int kind;
    int message;
    int need;
    int held;
    for (kind = 0; kind < 2; kind++) {
        for (message = 0; message < 4; message++) {
            for (need = 0; need < 8; need++) {
                table = table_of((DWORD)(kind | need << 2), 0x41, 5);
                for (held = 0; held < 8; held++) {
                    hold(held);
                    hits[held] = (char)('0' + give(TranslateAcceleratorA, hwnd, table, messages[message], 0x41));
                }
                hits[8] = 0;
                put(kind ? "grid.virtual." : "grid.char.");
                put(names[message]);
                put(".");
                put_hex((DWORD)need);
                put("=");
                put(hits);
                put("\r\n");
                DestroyAcceleratorTable(table);
            }
        }
    }
    hold(8);
    table = table_of(1, 0x41, 5);
    line("side.plain", (DWORD)give(TranslateAcceleratorA, hwnd, table, KEYDOWN, 0x41));
    hold(16);
    line("toggled.plain", (DWORD)give(TranslateAcceleratorA, hwnd, table, KEYDOWN, 0x41));
    DestroyAcceleratorTable(table);
    table = table_of(5, 0x41, 5);
    line("toggled.shift", (DWORD)give(TranslateAcceleratorA, hwnd, table, KEYDOWN, 0x41));
    hold(8);
    line("side.shift", (DWORD)give(TranslateAcceleratorA, hwnd, table, KEYDOWN, 0x41));
    DestroyAcceleratorTable(table);
    hold(0);
}

static void single(const char *name, TRANSLATE call, HWND hwnd, DWORD flags, DWORD key, UINT message, WPARAM wparam) {
    HANDLE table = table_of(flags, key, 5);
    int answer = give(call, hwnd, table, message, wparam);
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
    DestroyAcceleratorTable(table);
}

static void bits(HWND hwnd) {
    single("bits.noinvert", TranslateAcceleratorA, hwnd, 0x03, 0x41, KEYDOWN, 0x41);
    single("bits.20", TranslateAcceleratorA, hwnd, 0x21, 0x41, KEYDOWN, 0x41);
    single("bits.40", TranslateAcceleratorA, hwnd, 0x41, 0x41, KEYDOWN, 0x41);
    single("bits.80", TranslateAcceleratorA, hwnd, 0x81, 0x41, KEYDOWN, 0x41);
    single("bits.char.60", TranslateAcceleratorA, hwnd, 0x60, 0x41, CHARACTER, 0x41);
    single("bits.key.0141", TranslateAcceleratorA, hwnd, 0x01, 0x0141, KEYDOWN, 0x41);
    single("bits.key.both", TranslateAcceleratorA, hwnd, 0x01, 0x0141, KEYDOWN, 0x0141);
    single("bits.wparam.0141", TranslateAcceleratorA, hwnd, 0x01, 0x41, KEYDOWN, 0x0141);
    single("bits.wparam.10041", TranslateAcceleratorA, hwnd, 0x01, 0x41, KEYDOWN, 0x10041);
    single("bits.char.0141", TranslateAcceleratorA, hwnd, 0x00, 0x41, CHARACTER, 0x0141);
    single("bits.char.10041", TranslateAcceleratorA, hwnd, 0x00, 0x41, CHARACTER, 0x10041);
    single("bits.wide.0141", TranslateAcceleratorW, hwnd, 0x01, 0x41, KEYDOWN, 0x0141);
    single("bits.wide.10041", TranslateAcceleratorW, hwnd, 0x01, 0x41, KEYDOWN, 0x10041);
    single("bits.wide.char.10041", TranslateAcceleratorW, hwnd, 0x00, 0x41, CHARACTER, 0x10041);
    single("bits.keyup", TranslateAcceleratorA, hwnd, 0x01, 0x41, 0x0101u, 0x41);
    single("bits.zero", TranslateAcceleratorA, hwnd, 0x01, 0, KEYDOWN, 0);
    single("bits.char.zero", TranslateAcceleratorA, hwnd, 0x00, 0, CHARACTER, 0);
    single("ansi.a.80", TranslateAcceleratorA, hwnd, 0x00, 0x80, CHARACTER, 0x80);
    single("ansi.a.80.euro", TranslateAcceleratorA, hwnd, 0x00, 0x20AC, CHARACTER, 0x80);
    single("ansi.a.euro", TranslateAcceleratorA, hwnd, 0x00, 0x20AC, CHARACTER, 0x20AC);
    single("ansi.a.e9", TranslateAcceleratorA, hwnd, 0x00, 0xE9, CHARACTER, 0xE9);
    single("ansi.a.key.80", TranslateAcceleratorA, hwnd, 0x01, 0x80, KEYDOWN, 0x80);
    single("ansi.a.pair", TranslateAcceleratorA, hwnd, 0x00, 0x3042, CHARACTER, 0xA082);
    single("ansi.a.pair.high", TranslateAcceleratorA, hwnd, 0x00, 0x3042, SYSCHAR, 0x1234A082);
    single("ansi.a.swapped", TranslateAcceleratorA, hwnd, 0x00, 0x3042, CHARACTER, 0x82A0);
    single("ansi.a.lead.dot", TranslateAcceleratorA, hwnd, 0x00, 0x30FB, CHARACTER, 0x82);
    single("ansi.a.lead.zero", TranslateAcceleratorA, hwnd, 0x00, 0, CHARACTER, 0x82);
    single("ansi.a.lead.same", TranslateAcceleratorA, hwnd, 0x00, 0x82, CHARACTER, 0x82);
    single("ansi.a.lead.quote", TranslateAcceleratorA, hwnd, 0x00, 0x201A, CHARACTER, 0x82);
    single("ansi.a.kana", TranslateAcceleratorA, hwnd, 0x00, 0xFF71, CHARACTER, 0xB1);
    single("ansi.w.kana", TranslateAcceleratorW, hwnd, 0x00, 0x3042, CHARACTER, 0x3042);
    single("ansi.w.80", TranslateAcceleratorW, hwnd, 0x00, 0x80, CHARACTER, 0x80);
    single("ansi.w.80.euro", TranslateAcceleratorW, hwnd, 0x00, 0x20AC, CHARACTER, 0x80);
    single("ansi.w.euro", TranslateAcceleratorW, hwnd, 0x00, 0x20AC, CHARACTER, 0x20AC);
}

static void shown(const char *name, TRANSLATE call, HWND hwnd, DWORD command, WPARAM wparam) {
    HANDLE table = table_of(1, 0x41, command);
    int answer;
    DWORD error;
    put(name);
    put("\r\n");
    recording = 2;
    answer = give(call, hwnd, table, KEYDOWN, wparam);
    error = GetLastError();
    recording = 0;
    put("  ret=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
    DestroyAcceleratorTable(table);
}

static HWND window(HINSTANCE instance, DWORD style, HANDLE menu) {
    HWND made = CreateWindowExA(0, "SakeAccelKeys", "keys", style, 0, 0, 320, 240, NULL, menu, instance, NULL);
    line("window", made != NULL);
    return made;
}

static void items(const char *kind, HWND hwnd) {
    static const DWORD commands[] = {0, 10, 11, 12, 20, 21, 22, 30, 40, 50, 99};
    static const char *const labels[] = {"zero", "top", "graytop", "offtop", "in", "grayin", "offin", "shut", "deep", "idle", "none"};
    int i;
    for (i = 0; i < 11; i++) {
        put(kind);
        shown(labels[i], TranslateAcceleratorA, hwnd, commands[i], 0x41);
    }
}

static void fresh(HINSTANCE instance) {
    HWND first = window(instance, OVERLAPPED, NULL);
    HWND second = window(instance, OVERLAPPED, NULL);
    HANDLE bar;
    HANDLE popup;
    system_menu = NULL;
    shown("fresh.first", TranslateAcceleratorA, first, 0xF060, 0x41);
    bar = told[0];
    popup = told[1];
    line("fresh.bar.null", bar == NULL);
    line("fresh.popup.of.bar", GetSubMenu(bar, 0) == popup);
    line("fresh.popup.count", (DWORD)GetMenuItemCount(popup));
    line("fresh.popup.kept", GetSystemMenu(first, 0) == popup);
    system_menu = GetSystemMenu(first, 0);
    shown("fresh.after", TranslateAcceleratorA, first, 0xF060, 0x41);
    line("fresh.bar.kept", told[0] == bar);
    system_menu = NULL;
    shown("fresh.second", TranslateAcceleratorA, second, 0xF060, 0x41);
    line("fresh.shared.bar", told[0] == bar);
    line("fresh.shared.popup", told[1] == popup);
}

void entry(void) {
    static WNDCLASSA wc;
    HINSTANCE instance;
    HWND plain;
    HWND bare;
    HWND menu;
    HWND gone;
    HANDLE table;
    MSG msg;
    int i;
    static const DWORD commands[] = {0xF000, 0xF010, 0xF020, 0xF030, 0xF060, 0xF100, 0xF120, 0xF130, 0xF061};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = instance;
    wc.class_name = "SakeAccelKeys";
    line("class", RegisterClassA(&wc) != 0);
    plain = window(instance, OVERLAPPED, NULL);
    bare = window(instance, WS_POPUP, NULL);
    menu = window(instance, OVERLAPPED, LoadMenuA(instance, "KEYSMENU"));
    recording = 1;
    grid(plain);
    line("grid.received", received);
    bits(plain);
    recording = 0;
    shown("to.plain.wide", TranslateAcceleratorW, plain, 5, 0x41);
    shown("to.menu.wide", TranslateAcceleratorW, menu, 20, 0x41);
    items("item.", menu);
    EnableWindow(plain, 0);
    EnableWindow(menu, 0);
    shown("to.disabled", TranslateAcceleratorA, plain, 5, 0x41);
    items("disabled.", menu);
    EnableWindow(plain, 1);
    EnableWindow(menu, 1);
    SetCapture(plain);
    shown("to.captured.self", TranslateAcceleratorA, plain, 5, 0x41);
    items("captured.", menu);
    ReleaseCapture();
    system_menu = GetSystemMenu(plain, 0);
    for (i = 0; i < 9; i++) {
        put("sys.");
        put_hex(commands[i]);
        shown(".plain", TranslateAcceleratorA, plain, commands[i], 0x41);
        put("sys.");
        put_hex(commands[i]);
        shown(".bare", TranslateAcceleratorA, bare, commands[i], 0x41);
    }
    system_menu = GetSystemMenu(menu, 0);
    shown("sys.menu.close", TranslateAcceleratorA, menu, 0xF060, 0x41);
    line("sys.listed", (DWORD)SetMenu(menu, LoadMenuA(instance, "CLOSEBAR")));
    shown("sys.listed.close", TranslateAcceleratorA, menu, 0xF060, 0x41);
    system_menu = GetSystemMenu(plain, 0);
    recording = 0;
    line("sys.gray", (DWORD)EnableMenuItem(system_menu, 0xF060, 1));
    shown("sys.gray.close", TranslateAcceleratorA, plain, 0xF060, 0x41);
    EnableMenuItem(system_menu, 0xF060, 0);
    SetCapture(bare);
    shown("sys.captured.close", TranslateAcceleratorA, plain, 0xF060, 0x41);
    ReleaseCapture();
    EnableWindow(plain, 0);
    shown("sys.disabled.close", TranslateAcceleratorA, plain, 0xF060, 0x41);
    EnableWindow(plain, 1);
    fresh(instance);
    gone = window(instance, OVERLAPPED, NULL);
    DestroyWindow(gone);
    shown("to.gone", TranslateAcceleratorA, gone, 5, 0x41);
    shown("to.gone.other", TranslateAcceleratorA, gone, 5, 0x42);
    shown("to.value", TranslateAcceleratorA, (HWND)0x1234, 5, 0x41);
    msg.hwnd = NULL;
    msg.message = KEYDOWN;
    msg.wparam = 0x41;
    msg.lparam = 1;
    msg.time = 0;
    msg.pt.x = 0;
    msg.pt.y = 0;
    SetLastError(MARK);
    line("null.both", (DWORD)TranslateAcceleratorA(NULL, NULL, &msg));
    line("null.both.error", GetLastError());
    SetLastError(MARK);
    line("null.both.wide", (DWORD)TranslateAcceleratorW(NULL, NULL, &msg));
    line("null.both.wide.error", GetLastError());
    table = table_of(1, 0x41, 5);
    DestroyAcceleratorTable(table);
    SetLastError(MARK);
    line("dropped.table", (DWORD)TranslateAcceleratorA(plain, table, &msg));
    line("dropped.table.error", GetLastError());
    SetLastError(MARK);
    line("gone.dropped", (DWORD)TranslateAcceleratorA(gone, table, &msg));
    line("gone.dropped.error", GetLastError());
    SetLastError(MARK);
    line("null.dropped", (DWORD)TranslateAcceleratorA(NULL, table, &msg));
    line("null.dropped.error", GetLastError());
    msg.message = 0x0101u;
    SetLastError(MARK);
    line("gone.keyup", (DWORD)TranslateAcceleratorA(gone, table, &msg));
    line("gone.keyup.error", GetLastError());
    put("accelkeys: exit\r\n");
    ExitProcess(42);
}

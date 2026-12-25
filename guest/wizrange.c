/*
 * 見えるウィザードの「インストール中」のページの、進み具合の棒 (msctls_progress32 を元にしたクラス) の範囲・状態・光の縦断シナリオ。体験版
 * c02c の Inno Setup は、棒の範囲を 0〜65535 にして、普通の状態にする PBM_SETSTATE を送る。
 *
 * 見えない棒と見える棒の範囲を PBM_SETRANGE と PBM_SETRANGE32 で替え、PBM_SETSTATE に普通の状態と知らない状態を渡し、いろいろな幅の
 * 塗りの上を光が流れる絵の全ての行の要約を書く。視覚スタイルの部品 7 (光が流れる間、塗りを明るくする絵) は、幅 100 では画素を全て、
 * 他の幅では要約を書く。棒の部品は guest/wizmeter.h、資源は guest/wizprog.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizrange"
#include "wizmeter.h"

IMPORT HANDLE WINAPI OpenThemeData(HWND hwnd, const unsigned short *classes);
IMPORT LONG WINAPI DrawThemeBackground(HANDLE theme, HANDLE dc, int part, int state, const RECT *rect, const RECT *clip);

#define PBM_SETRANGE32 0x0406u
#define PBM_SETSTATE 0x0410u

/* 左から `width` 列の、全ての行の画素の FNV-1a の要約。 */
static DWORD whole(int width) {
    DWORD hash = 0x811C9DC5u;
    int x;
    int y;
    for (y = 0; y < TALL; y++) {
        const DWORD *row = &bits[y * WIDE];
        for (x = 0; x < width; x++) {
            hash = (hash ^ (row[x] & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    return hash;
}

/* PBM_SETSTATE と、その後の状態と絵。 */
static void turn(DWORD value) {
    tell("state", PBM_SETSTATE, value, 0);
    put_value("dirty", dirty());
    put("\r\n");
    tell("state.get", PBM_GETSTATE, 0, 0);
}

/* 範囲を替えた後の、描き直しと絵と位置。 */
static void ranged(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    tell(name, msg, wparam, lparam);
    put_value("dirty", dirty());
    put(" ");
    shot(name);
    tell("pos.get", PBM_GETPOS, 0, 0);
    tell("high.get", PBM_GETRANGE, 0, 0);
    tell("low.get", PBM_GETRANGE, 1, 0);
}

/* 範囲が 0〜WIDE の棒の塗りを `right` 列まで伸ばして、光を端まで流す。届いたものを先に配って、応答の無いウィンドウにされないようにする。 */
static void flow(int right) {
    MSG msg;
    int i;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SendMessageA(bar, PBM_SETPOS, (WPARAM)right, 0);
    Sleep(600);
    step(2);
    step(3);
    put_value("flow", (DWORD)right);
    put("\r\n");
    for (i = 0; i <= (right + 126) / 12 + 1; i++) {
        BOOL marked = step(2);
        capture();
        put(" ");
        put_hex((DWORD)marked);
        put(" ");
        put_hex(whole(right + 2));
        put("\r\n");
    }
}

/* 部品 7 を地 `ground` に幅 `width` で描く。 */
static void pulse(HANDLE theme, int width, DWORD ground) {
    RECT rect = {0, 0, width, TALL};
    LONG result;
    DWORD error;
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        for (x = 0; x < WIDE && x < width + 2; x++) {
            bits[y * WIDE + x] = ground;
        }
    }
    SetLastError(1234u);
    result = DrawThemeBackground(theme, memory, 7, 1, &rect, NULL);
    error = GetLastError();
    GdiFlush();
    put_value("pulse width", (DWORD)width);
    put_value(" ground", ground);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
    put_value(" digest", whole(width < WIDE ? width + 1 : WIDE));
    put("\r\n");
}

/* 描いた部品 7 の全ての行を、上の 8 ビットも合わせて、続く同じ画素をまとめて書く。 */
static void runs(int width) {
    int x;
    int y;
    for (y = 0; y < TALL; y++) {
        const DWORD *row = &bits[y * WIDE];
        for (x = 0; x < width;) {
            DWORD color = row[x];
            int run = 0;
            while (x < width && row[x] == color) {
                x++;
                run++;
            }
            put(" ");
            put_hex(color);
            put("*");
            put_count(run);
        }
        put("\r\n");
    }
}

void entry(void) {
    static const unsigned short PROGRESS[] = {'P', 'r', 'o', 'g', 'r', 'e', 's', 's', 0};
    static const int FLOWS[] = {1, 5, 12, 23, 33, 40, 41, 60, 97};
    BITMAPINFO1 info = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    HANDLE theme;
    HWND inner;
    HWND page;
    int i;
    (void)&focus;
    (void)&picture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    activate_varies = 1;
    form = open_wizard(&inner);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    inherit("msctls_progress32", "SakeBar", bar_proc, 5, 5);
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 47, 66, WIDE, 219, inner);
    bar = window("bar", 5, "SakeBar", 0, 0x44000001u, "", 0, 39, WIDE, TALL, page);
    held = 1;

    /* 見えない棒。 */
    logging = 1;
    tell("hidden.range32", PBM_SETRANGE32, 0, 0x200);
    tell("hidden.pos", PBM_GETPOS, 0, 0);
    tell("hidden.range", PBM_SETRANGE, 0, (LPARAM)0xFFFF0000u);
    tell("hidden.low", PBM_GETRANGE, 1, 0);
    tell("hidden.zero", PBM_SETPOS, 0, 0);
    turn(1);
    turn(0);
    turn(4);
    logging = 0;
    reveal(bar);
    reveal(page);
    deliver();

    /* 見える棒。 */
    go("mid", 0x8000);
    settle("mid.end");
    logging = 1;
    turn(1);
    turn(0);
    turn(4);
    turn(0xFFFFFFFFu);
    ranged("less", PBM_SETRANGE, 0, (LPARAM)0x7FFF0000u);
    ranged("more", PBM_SETRANGE32, 0, 0xC000);
    ranged("above", PBM_SETRANGE32, 0x4000, 0xF000);
    ranged("wide", PBM_SETRANGE32, 0, WIDE);
    logging = 0;

    /* いろいろな幅の塗りの上の光。 */
    for (i = 0; i < 9; i++) {
        flow(FLOWS[i]);
    }

    theme = OpenThemeData(form, PROGRESS);
    for (i = 1; i <= 45; i++) {
        pulse(theme, i, 0);
    }
    pulse(theme, 365, 0x0F7B0Fu);
    pulse(theme, WIDE, 0xFFFFFFu);
    pulse(theme, 100, 0xFFFFFFu);
    runs(100);
    pulse(theme, 100, 0);
    runs(100);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}

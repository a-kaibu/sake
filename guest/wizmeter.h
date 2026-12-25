/*
 * 見えるウィザードの「インストール中」のページの、進み具合の棒 (msctls_progress32 を元にしたクラス) を調べるシナリオの部品。棒を作り、
 * 届いたタイマーを数え、位置を送り、タイマーを一つずつ渡して、描いた絵の要約を書く。使うシナリオは SCENARIO を定めてから読み込む。
 */
#define WIZARD_PARTS_ONLY
#define WATCHED 12
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"

IMPORT DWORD WINAPI GetTickCount(void);
IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

#define PBM_SETRANGE 0x0401u
#define PBM_SETPOS 0x0402u
#define PBM_GETRANGE 0x0407u
#define PBM_GETPOS 0x0408u
#define PBM_GETSTATE 0x0411u
/* 棒の大きさと、フォームの中の左上 (中のページの 47,66 のページの 0,39)。 */
#define WIDE 487
#define TALL 19
#define LEFT 47
#define TOP 105
/* 進むのにかかる時間 (ms)。 */
#define SPAN 500

static HWND bar;
static HWND form;
static HANDLE memory;
static DWORD *bits;
static int held;
static int moves;
static int rests;
static DWORD asked_before;
static DWORD asked_after;

static LRESULT CALLBACK bar_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_TIMER && held) {
        if (wparam == 2) {
            moves++;
        } else {
            rests++;
        }
        return 0;
    }
    return derived_proc(hwnd, msg, wparam, lparam);
}

static inline DWORD tell(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(bar, msg, wparam, lparam);
    call_end(name, (DWORD)result);
    return (DWORD)result;
}

/* `ms` の間に届くものを配り、番号 2 と 3 のタイマーが届いたかを書く。 */
static inline void rest(const char *name, DWORD ms) {
    MSG msg;
    DWORD from = GetTickCount();
    moves = rests = 0;
    do {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(20);
    } while (GetTickCount() - from < ms);
    put(name);
    put_value(" moves", moves != 0);
    put_value(" rests", rests != 0);
    put("\r\n");
}

/* 棒の絵を写す。 */
static inline void capture(void) {
    HANDLE dc = GetDC(form);
    BitBlt(memory, 0, 0, WIDE, TALL, dc, LEFT, TOP, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(form, dc);
}

/* 塗った画素の右の端の次の列 (塗っていなければ 0)。 */
static inline int filled(void) {
    int x = WIDE - 1;
    while (x > 0 && ((bits[9 * WIDE + x] & 0xFFFFFFu) == 0xE6E6E6u || (bits[9 * WIDE + x] & 0xFFFFFFu) == 0xBCBCBCu)) {
        x--;
    }
    return x == 0 ? 0 : x + 1;
}

/* 5 つの行の画素の FNV-1a の要約。 */
static inline DWORD digest(void) {
    static const int ROWS[] = {0, 1, 9, 17, 18};
    DWORD hash = 0x811C9DC5u;
    int i;
    int x;
    for (i = 0; i < 5; i++) {
        const DWORD *row = &bits[ROWS[i] * WIDE];
        for (x = 0; x < WIDE; x++) {
            hash = (hash ^ (row[x] & 0xFFFFFFu)) * 0x01000193u;
        }
    }
    return hash;
}

/* 中ほどの行の色と続く数。 */
static inline void middle(void) {
    const DWORD *row = &bits[9 * WIDE];
    int x;
    for (x = 0; x < WIDE;) {
        DWORD color = row[x] & 0xFFFFFFu;
        int run = 0;
        while (x < WIDE && (row[x] & 0xFFFFFFu) == color) {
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

static inline void shot(const char *name) {
    capture();
    put(name);
    put_value(" filled", (DWORD)filled());
    put_value(" digest", digest());
    put("\r\n");
}

static inline BOOL dirty(void) {
    RECT rect = {0, 0, 0, 0};
    return GetUpdateRect(bar, &rect, 0);
}

/* 番号 `id` のタイマーを一つ渡し、描き直すところがあれば描かせる。 */
static inline BOOL step(int id) {
    BOOL marked;
    derived_proc(bar, WM_TIMER, (WPARAM)id, 0);
    marked = dirty();
    UpdateWindow(bar);
    return marked;
}

static inline void steps(const char *name, int id, int count) {
    int i;
    for (i = 0; i < count; i++) {
        put_value("dirty", step(id));
        put(" ");
        shot(name);
    }
}

/* 位置を送る。前後の時刻を覚える。 */
static inline void go(const char *name, DWORD position) {
    asked_before = GetTickCount();
    tell(name, PBM_SETPOS, position, 0);
    asked_after = GetTickCount();
    put_value("dirty", dirty());
    UpdateWindow(bar);
    put(" ");
    shot(name);
}

/* 位置 `position` の棒の幅。 */
static inline int width_of(DWORD position) {
    return (int)((position * WIDE + 32767) / 65535);
}

/* 40 ms ごとにタイマーを渡し、`from` から `to` へまっすぐ伸びる式の幅かを確かめる (塗りの右には 0 か 1 画素の縁がある)。 */
static inline void grow(const char *name, DWORD from, DWORD to, int count) {
    int fits = 0;
    int i;
    for (i = 0; i < count; i++) {
        DWORD least;
        DWORD most;
        DWORD ms;
        int right;
        Sleep(40);
        least = GetTickCount() - asked_after;
        step(2);
        most = GetTickCount() - asked_before;
        capture();
        right = filled();
        for (ms = least; ms <= most; ms++) {
            int width = width_of(ms >= SPAN ? to : from + (to - from) * ms / SPAN);
            if (right == width || right == width - 1) {
                fits++;
                break;
            }
        }
    }
    put(name);
    put_value(" fits", fits == count);
    put("\r\n");
}

/* 伸び終わるまで待って、番号 2 のタイマーを二つ渡す。 */
static inline void settle(const char *name) {
    Sleep(600);
    steps(name, 2, 2);
}

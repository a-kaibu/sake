/*
 * ウィンドウを作る・見せる・重ね順を替える・活性にする・フォーカスを移す・壊すへ、乱数の呼び出しの列を当てる。
 *
 * ウィンドウは 4 つまで。子は先に作ったウィンドウのどれかの子にする。一手ごとに、答えと最後のエラーと、活性とフォーカスのウィンドウと、
 * 各ウィンドウの親・子の並び・見え方を書く。ハンドルは作った場所の字 (a から d) で書く。
 */
#define OUT_HELD 4096
#include "answer.h"
#include "user.h"
#include "input.h"

typedef struct {
    DWORD act, at, other, way;
} OP;

enum { STEPS = 24, ROUNDS = 40, SLOTS = 4 };

#include "sequence.h"

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI SetActiveWindow(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define GW_HWNDNEXT 2u
#define GW_CHILD 5u

static HWND windows[SLOTS];
static HWND gone[SLOTS];

static void shown(HWND hwnd) {
    DWORD at;
    char name[2] = {0, 0};
    if (hwnd == NULL) {
        put("-");
        return;
    }
    for (at = 0; at < SLOTS; at++) {
        if (windows[at] == hwnd) {
            name[0] = (char)('a' + at);
            put(name);
            return;
        }
    }
    for (at = 0; at < SLOTS; at++) {
        if (gone[at] == hwnd) {
            name[0] = (char)('A' + at);
            put(name);
            return;
        }
    }
    put("?");
}

/* `first` からの兄弟のうち、自分のものを順に書く。 */
static void row(HWND first) {
    HWND at;
    int left = 256;
    for (at = first; at != NULL && left > 0; at = GetWindow(at, GW_HWNDNEXT), left--) {
        DWORD slot;
        for (slot = 0; slot < SLOTS; slot++) {
            if (windows[slot] == at) {
                shown(at);
            }
        }
    }
}

static void all(void) {
    DWORD at;
    put(" active=");
    shown(GetActiveWindow());
    put(" focus=");
    shown(GetFocus());
    for (at = 0; at < SLOTS; at++) {
        if (windows[at] != NULL) {
            put(" ");
            shown(windows[at]);
            put(":");
            shown(GetParent(windows[at]));
            put(IsWindowVisible(windows[at]) ? "v" : "h");
            row(GetWindow(windows[at], GW_CHILD));
        }
    }
    put("\r\n");
}

/* 消えた物と同じ値の新しいハンドルを取り違えないように、同じ値の古い名前を消す。 */
static void forget(HWND made) {
    DWORD at;
    for (at = 0; at < SLOTS; at++) {
        if (gone[at] == made) {
            gone[at] = NULL;
        }
    }
}

static void note(const char *name, DWORD at, HWND value) {
    DWORD error = GetLastError();
    put(name);
    shown(windows[at]);
    put("=");
    shown(value);
    put(" error=");
    put_hex(error);
}

static void plan(OP *op) {
    op->act = roll(12);
    op->at = roll(SLOTS);
    op->other = roll(SLOTS);
    op->way = roll(8);
}

static const int SHOWS[] = {0, 4, 5, 8};

static void run(const OP *op) {
    HWND hwnd = windows[op->at];
    if (op->act < 3) {
        if (hwnd != NULL) {
            put("keep");
            return;
        }
        {
            HWND parent = op->way < 3 ? windows[op->other] : NULL;
            DWORD style = parent != NULL ? 0x40000000u : (op->way < 6 ? 0x00CF0000u : 0x80000000u);
            HWND made;
            SetLastError(MARK);
            made = CreateWindowExA(0, "Random", "r", style, 10, 10, 120, 90, parent, NULL, GetModuleHandleA(NULL), NULL);
            {
                DWORD error = GetLastError();
                if (made != NULL) {
                    forget(made);
                    windows[op->at] = made;
                }
                put("create ");
                shown(made);
                put(" style=");
                put_hex(style);
                put(" parent=");
                shown(parent);
                put(" error=");
                put_hex(error);
            }
        }
        return;
    }
    if (hwnd == NULL) {
        put("none");
        return;
    }
    if (op->act < 4) {
        BOOL got;
        DWORD i;
        SetLastError(MARK);
        got = DestroyWindow(hwnd);
        put("destroy ");
        shown(hwnd);
        put(got ? " 1" : " 0");
        put(" error=");
        put_hex(GetLastError());
        for (i = 0; i < SLOTS; i++) {
            if (windows[i] != NULL && !IsWindow(windows[i])) {
                gone[i] = windows[i];
                windows[i] = NULL;
            }
        }
    } else if (op->act < 7) {
        BOOL was;
        SetLastError(MARK);
        was = ShowWindow(hwnd, SHOWS[op->way % 4]);
        put("show ");
        shown(hwnd);
        put_hex((DWORD)SHOWS[op->way % 4]);
        put(was ? " 1" : " 0");
        put(" error=");
        put_hex(GetLastError());
    } else if (op->act < 9) {
        HWND after = op->way < 3 ? NULL : (op->way < 5 ? (HWND)1 : windows[op->other]);
        BOOL got;
        SetLastError(MARK);
        got = SetWindowPos(hwnd, after, 0, 0, 0, 0, 0x0003u | (op->way & 1 ? 0x0010u : 0));
        put("order ");
        shown(hwnd);
        put(" after=");
        if (after == (HWND)1) {
            put("bottom");
        } else {
            shown(after);
        }
        put(got ? " 1" : " 0");
        put(" error=");
        put_hex(GetLastError());
    } else if (op->act < 11) {
        HWND previous;
        SetLastError(MARK);
        previous = SetActiveWindow(hwnd);
        note("activate ", op->at, previous);
    } else {
        HWND previous;
        SetLastError(MARK);
        previous = SetFocus(hwnd);
        note("focus ", op->at, previous);
    }
}

static void fresh(void) {
}

static void drop(void) {
    DWORD at;
    for (at = 0; at < SLOTS; at++) {
        if (windows[at] != NULL && IsWindow(windows[at])) {
            DestroyWindow(windows[at]);
        }
        windows[at] = NULL;
        gone[at] = NULL;
    }
}

void entry(void) {
    WNDCLASSA wc = {0};
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "Random";
    RegisterClassA(&wc);
    begin("winrandom");
    take_last_input();
    play(ROUNDS);
    finish("winrandom");
}

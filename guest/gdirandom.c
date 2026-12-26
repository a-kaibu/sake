/*
 * GDI の選択とオブジェクトの寿命へ、乱数の呼び出しの列を当てる。
 *
 * メモリの DC・ビットマップ・ペン・ブラシ・フォントを作り、選び、選んだまま消し、消したハンドルを使い、DC の状態を積んで戻す。
 * 一手ごとに、答えと最後のエラーと、どの DC が何を選んでいるかと、物の種類を書く。
 * 消した物は、種類ではなく、GetObjectA でまだ読めるか (最後のエラーが変われば ! を添える) を書く。消した後の GetObjectType の答えは、ハンドルの表の同じ場所を別の物が使うまで変わらず、いつ使われるかは
 * ほかのプロセスにもよる。
 * 終わりに、消したのに DC が選び続けている場面を、一番短い列に縮めて書く。
 */
#define OUT_HELD 4096
#include "answer.h"
#include "gdi.h"
#include "lowhandle.h"

typedef struct {
    DWORD act, dc, kind, at;
    int level;
} OP;

enum { STEPS = 40, ROUNDS = 24 };

#include "sequence.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT HGDIOBJ WINAPI CreateBitmap(int width, int height, UINT planes, UINT depth, const void *bits);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT int WINAPI SaveDC(HDC dc);
IMPORT BOOL WINAPI RestoreDC(HDC dc, int level);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);

enum { BITMAPS, PENS, BRUSHES, FONTS, KINDS };
enum { DCS = 2, EACH = 2 };

static const UINT TYPES[KINDS] = {7, 1, 2, 6};
/* 種類ごとの名前の初めの字。作り直す前の物は大文字、DC が初めから選んでいる物は種類の番号。 */
static const char LETTERS[KINDS] = {'a', 'd', 'g', 'j'};

static HDC dcs[DCS];
static HGDIOBJ things[KINDS][EACH], before[KINDS][EACH], stock[KINDS];
/* 消す呼び出しが TRUE を返したか。 */
static BOOL gone[KINDS][EACH], gone_dc[DCS];

static void letter(DWORD code) {
    char name[2] = {(char)code, 0};
    put(name);
}

static void shown(HGDIOBJ object) {
    DWORD kind, at;
    if (object == NULL) {
        put("-");
        return;
    }
    for (kind = 0; kind < KINDS; kind++) {
        if (stock[kind] == object) {
            letter('0' + kind);
            return;
        }
        for (at = 0; at < EACH; at++) {
            if (things[kind][at] == object) {
                letter(LETTERS[kind] + at);
                return;
            }
        }
    }
    for (kind = 0; kind < KINDS; kind++) {
        for (at = 0; at < EACH; at++) {
            if (before[kind][at] == object) {
                letter(LETTERS[kind] + at - 'a' + 'A');
                return;
            }
        }
    }
    put("?");
}

/* 種類の番号の一の位。消した物は、まだ読めれば +、読めなければ -。 */
static void kind_of(HGDIOBJ object, BOOL deleted) {
    BYTE room[60];
    if (!deleted) {
        letter('0' + GetObjectType(object) % 10);
        return;
    }
    SetLastError(MARK);
    put(GetObjectA(object, sizeof room, room) != 0 ? "+" : "-");
    put(GetLastError() == MARK ? "" : "!");
}

static void all(void) {
    DWORD dc, kind, at;
    for (dc = 0; dc < DCS; dc++) {
        put(" ");
        kind_of(dcs[dc], gone_dc[dc]);
        put(":");
        for (kind = 0; kind < KINDS; kind++) {
            shown(GetCurrentObject(dcs[dc], TYPES[kind]));
        }
    }
    for (kind = 0; kind < KINDS; kind++) {
        put(" ");
        for (at = 0; at < EACH; at++) {
            kind_of(things[kind][at], gone[kind][at]);
        }
    }
    put("\r\n");
}

static HGDIOBJ create(DWORD kind, DWORD at) {
    if (kind == BITMAPS) {
        return CreateBitmap(4 + (int)at, 4, 1, 1, NULL);
    }
    if (kind == PENS) {
        return CreatePen(0, 1 + (int)at, RGB(at, 2, 3));
    }
    if (kind == BRUSHES) {
        return CreateSolidBrush(RGB(at, 5, 6));
    }
    return CreateFontA(-12 - (int)at, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "Arial");
}

static HGDIOBJ make(DWORD kind, DWORD at) {
    HGDIOBJ made;
    LOW_HANDLE(made, create(kind, at));
    return made;
}

/* 新しい物。消えた物と同じ番号のハンドルでも取り違えないように、同じ番号の古い名前を消す。 */
static void remake(DWORD kind, DWORD at) {
    HGDIOBJ made = make(kind, at);
    DWORD i;
    gone[kind][at] = FALSE;
    before[kind][at] = things[kind][at];
    things[kind][at] = made;
    for (i = 0; i < EACH; i++) {
        if (before[kind][i] == made) {
            before[kind][i] = NULL;
        }
    }
}

static void plan(OP *op) {
    op->act = roll(16);
    op->dc = roll(DCS);
    op->kind = roll(KINDS);
    op->at = roll(EACH);
    op->level = (int)roll(5) - 2;
}

/* 答えの後に最後のエラーを書く。 */
static void said(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" ");
    put_hex(error);
}

static void run(const OP *op) {
    HDC dc = dcs[op->dc];
    HGDIOBJ *thing = &things[op->kind][op->at];
    HGDIOBJ old;
    DWORD error;
    SetLastError(MARK);
    if (op->act < 7) {
        old = op->act == 0 ? stock[op->kind] : *thing;
        put("select ");
        letter('0' + op->dc);
        shown(old);
        SetLastError(MARK);
        old = SelectObject(dc, old);
        error = GetLastError();
        put("=");
        shown(old);
        put(" ");
        put_hex(error);
    } else if (op->act < 11) {
        /* 消した物は、五回に四回は作り直し、残りはもう一度消す。 */
        if (gone[op->kind][op->at] && op->level != 0) {
            put("make ");
            remake(op->kind, op->at);
            shown(*thing);
        } else {
            BOOL deleted;
            put("delete ");
            shown(*thing);
            SetLastError(MARK);
            deleted = DeleteObject(*thing);
            said("", (DWORD)deleted);
            gone[op->kind][op->at] = gone[op->kind][op->at] || deleted;
        }
    } else if (op->act < 13) {
        put("save ");
        letter('0' + op->dc);
        SetLastError(MARK);
        said("", (DWORD)SaveDC(dc));
    } else if (op->act < 15) {
        put("restore ");
        letter('0' + op->dc);
        put_hex((DWORD)op->level);
        SetLastError(MARK);
        said("", (DWORD)RestoreDC(dc, op->level));
    } else if (!gone_dc[op->dc] && op->level != 0) {
        /* DC を続けて使う列を長くするため、消すのは五回に一回にし、残りは初めのビットマップを選ぶ。 */
        put("reset ");
        letter('0' + op->dc);
        old = SelectObject(dc, stock[BITMAPS]);
        put("=");
        shown(old);
    } else if (!gone_dc[op->dc]) {
        put("gone ");
        letter('0' + op->dc);
        SetLastError(MARK);
        gone_dc[op->dc] = DeleteDC(dc);
        said("", (DWORD)gone_dc[op->dc]);
    } else {
        put("dc ");
        letter('0' + op->dc);
        dcs[op->dc] = CreateCompatibleDC(NULL);
        gone_dc[op->dc] = FALSE;
    }
}

static void fresh(void) {
    DWORD i, kind;
    for (i = 0; i < DCS; i++) {
        dcs[i] = CreateCompatibleDC(NULL);
        gone_dc[i] = FALSE;
    }
    for (kind = 0; kind < KINDS; kind++) {
        stock[kind] = GetCurrentObject(dcs[0], TYPES[kind]);
        for (i = 0; i < EACH; i++) {
            things[kind][i] = make(kind, i);
            before[kind][i] = NULL;
            gone[kind][i] = FALSE;
        }
    }
    put("fresh\r\n");
}

static void drop(void) {
    DWORD i, kind;
    put("left ");
    for (i = 0; i < DCS; i++) {
        SetLastError(MARK);
        letter('0' + (DWORD)DeleteDC(dcs[i]));
        letter(GetLastError() == MARK ? ' ' : '!');
    }
    for (kind = 0; kind < KINDS; kind++) {
        put(" ");
        for (i = 0; i < EACH; i++) {
            letter('0' + (DWORD)DeleteObject(things[kind][i]));
        }
    }
    put("\r\n");
}

/* 消す呼び出しが TRUE を返した物を、DC がまだ選んでいる。選んでいる物は `all` と同じ順に読む。 */
static BOOL dangling(void) {
    DWORD dc, kind, at;
    BOOL found = FALSE;
    for (dc = 0; dc < DCS; dc++) {
        for (kind = 0; kind < KINDS; kind++) {
            HGDIOBJ now = GetCurrentObject(dcs[dc], TYPES[kind]);
            for (at = 0; at < EACH; at++) {
                found = found || (!gone_dc[dc] && gone[kind][at] && now == things[kind][at]);
            }
        }
    }
    return found;
}

/* 選んだまま消した物を、選び直し、もう一度消し、積んだ状態だけが持つようにしてから戻し、外す。種類ごとに書く。 */
static void reselect(void) {
    static const OP SCENE[] = {{1, 0, 0, 0, 1}, {11, 0, 0, 0, 1}, {7, 0, 0, 0, 0}, {1, 0, 0, 0, 1}, {7, 0, 0, 0, 0}, {0, 0, 0, 0, 1}, {7, 0, 0, 0, 0}, {13, 0, 0, 0, 1}, {0, 0, 0, 0, 1}, {7, 0, 0, 0, 0}};
    DWORD kind, i;
    for (kind = 0; kind < KINDS; kind++) {
        fresh();
        for (i = 0; i < sizeof SCENE / sizeof *SCENE; i++) {
            OP op = SCENE[i];
            op.kind = kind;
            run(&op);
            all();
            put_held();
        }
        drop();
        put_held();
    }
}

void entry(void) {
    begin("gdirandom");
    play(ROUNDS);
    reselect();
    shrink(ROUNDS, dangling);
    finish("gdirandom");
}

/*
 * IDirectDrawSurface7::Blt の旗の組と、転送元・矩形・DDBLTFX・Lock の具合の組で、どの誤りが先に返るか。
 *
 * 旗を二つずつ重ね、転送元のある時と無い時の答えと、転送先の一行目の画素を書く。面はシステムメモリの 16 ビットで、
 * 表示のドライバーに依らない。
 */
#include "ddbits.h"

#define BITS 16

struct part {
    const char *name;
    DWORD flags;
    DWORD effects;
    DWORD rop;
};

static const struct part PARTS[] = {
    {"none", 0, 0, 0},
    {"fill", 0x400, 0, 0},
    {"mirror", 0x800, 2, 0},
    {"arith", 0x800, 1, 0},
    {"rot90", 0x800, 0x10, 0},
    {"ddrops", 0x1000, 0, 0},
    {"keydest", 0x2000, 0, 0},
    {"keydestover", 0x4000, 0, 0},
    {"keysrc", 0x8000, 0, 0},
    {"keysrcover", 0x10000, 0, 0},
    {"copy", 0x20000, 0, 0xcc0020},
    {"black", 0x20000, 0, 0x42},
    {"white", 0x20000, 0, 0xff0062},
    {"invert", 0x20000, 0, 0x660046},
    {"norop", 0x20000, 0, 0},
    {"angle", 0x40000, 0, 0},
    {"depth", 0x2000000, 0, 0},
    {"bit29", 0x20000000, 0, 0},
};
#define PART_COUNT (sizeof PARTS / sizeof PARTS[0])

enum odd { USUAL, NO_FX, SMALL_FX, OUTSIDE_TO, EMPTY_FROM, OUTSIDE_FROM, SCALED, LOCKED_TO, LOCKED_FROM, SAME, ODD_COUNT };
static const char *const ODDS[] = {"usual", "nofx", "smallfx", "to.outside", "from.empty", "from.outside", "scaled", "to.locked", "from.locked", "same"};

static void row(void *to, void *from, const struct part *a, const struct part *b, int with_source, enum odd odd) {
    static RECT outside = {2, 0, WIDTH + 2, HEIGHT};
    static RECT empty = {1, 1, 1, 1};
    static RECT small = {1, 0, 3, 1};
    RECT *to_rect = odd == OUTSIDE_TO ? &outside : NULL;
    RECT *from_rect = odd == OUTSIDE_FROM ? &outside : odd == EMPTY_FROM ? &empty : odd == SCALED ? &small : NULL;
    void *locked = odd == LOCKED_TO ? to : odd == LOCKED_FROM ? from : NULL;
    void *source = odd == SAME ? to : from;
    HRESULT hr;
    bytes(from, BITS, 0x31, 0);
    bytes(to, BITS, 0xc5, 0);
    clear(fx, 25);
    if (odd == SMALL_FX) {
        fx[0] = 96;
    }
    fx[1] = a->effects | b->effects;
    fx[2] = a->rop | b->rop;
    fx[20] = 0x1234;
    fx[23] = fx[24] = 0x3e31;
    if (locked != NULL) {
        clear(desc, 31);
        ((LOCK)SLOT(locked, 25))(locked, NULL, desc, 1, NULL);
    }
    hr = ((BLT)SLOT(to, 5))(to, to_rect, with_source ? source : NULL, from_rect, a->flags | b->flags, odd == NO_FX ? NULL : fx);
    if (locked != NULL) {
        ((CALL2)SLOT(locked, 32))(locked, NULL);
    }
    put(a->name);
    put("+");
    put(b->name);
    put(with_source ? " source " : " alone ");
    put(ODDS[odd]);
    word("hr", (DWORD)hr);
    bytes(to, BITS, 0, 1);
    put("\r\n");
}

void entry(void) {
    void *dd = NULL;
    void *to;
    void *from;
    DWORD a;
    DWORD b;
    int with_source;
    int odd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddmix: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_V7, NULL));
    line("level", (DWORD)((LEVEL)SLOT(dd, 20))(dd, NULL, 8));
    to = surface(dd, BITS);
    from = surface(dd, BITS);
    for (with_source = 1; with_source >= 0; with_source--) {
        for (a = 0; a < PART_COUNT; a++) {
            for (b = a + 1; b < PART_COUNT; b++) {
                if (PARTS[a].rop == 0 || PARTS[b].rop == 0) {
                    row(to, from, &PARTS[a], &PARTS[b], with_source, USUAL);
                }
            }
        }
    }
    /* 転送元に色のキーがある時の、キーの旗とほかの旗の組。 */
    {
        DWORD key[2] = {0x3e31, 0x3e31};
        line("setkey", (DWORD)((CALL3)SLOT(from, 29))(from, 8, key));
        for (a = 0; a < PART_COUNT; a++) {
            row(to, from, &PARTS[8], &PARTS[a], 1, USUAL);
        }
        line("nokey", (DWORD)((CALL3)SLOT(from, 29))(from, 8, NULL));
    }
    for (with_source = 1; with_source >= 0; with_source--) {
        for (a = 0; a < PART_COUNT; a++) {
            for (odd = NO_FX; odd < ODD_COUNT; odd++) {
                row(to, from, &PARTS[0], &PARTS[a], with_source, (enum odd)odd);
            }
        }
    }
    ((CALL1)SLOT(from, 2))(from);
    ((CALL1)SLOT(to, 2))(to);
    ((CALL1)SLOT(dd, 2))(dd);
    put("ddmix: exit\r\n");
    ExitProcess(42);
}

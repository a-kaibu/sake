/*
 * CreateSurface の性質・旗・大きさ・形式の組を決まった乱数で選び、答えと作った面の記述を一行ずつ書く。
 * 主面の高さ・幅・行の幅は画面で決まるので 0 と書く。
 */
#include "ddmake.h"

#ifndef ROWS
#define ROWS 600
#endif

#ifndef SEED
#define SEED 0x2545f491u
#endif

static DWORD seed = SEED;

static DWORD next(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

static DWORD below(DWORD end) {
    return (next() >> 8) % end;
}

/* `percent` の割合で真。 */
static int chance(DWORD percent) {
    return below(100) < percent;
}

#define PICK(table) (table)[below(sizeof(table) / sizeof((table)[0]))]

static const DWORD KINDS[] = {0, PLAIN, PLAIN, PLAIN, TEXTURE, TEXTURE, TEXTURE, 0x200, ZBUFFER, ZBUFFER, 0x2000, 0x2000 | PLAIN, 0x2000 | TEXTURE, 0x800000};
static const DWORD PLACES[] = {0, 0, SYSTEM, SYSTEM, SYSTEM, VIDEO, VIDEO, 0x10000000u | VIDEO, 0x20000000u | VIDEO, 0x10000000u};
static const DWORD GROUPS[] = {0, 0, 0, 0, 0, COMPLEX | MIPMAP, COMPLEX | MIPMAP, MIPMAP, COMPLEX, FLIP | COMPLEX, FLIP | COMPLEX, FLIP};
static const DWORD MORE[] = {0x4, 0x8, 0x10, 0x10, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0xfe00, 0xfe00, 0x600, 0x3600, 0x400, 0x10000, 0x20000, 0x40000, 0x80000, 0x100000, 0x200000, 0x400000, 0x4000000, 0x8000000, 0x80000000u};
static const DWORD SIZES[][2] = {{16, 8}, {16, 16}, {16, 16}, {8, 8}, {1, 1}, {5, 3}, {64, 16}, {2, 2}, {4, 4}, {130, 2}, {32, 1}, {1, 32}, {300, 4}, {128, 128}};
static const DWORD COUNTS[] = {0, 1, 2, 3, 4, 5, 6, 8, 16, 24, 32};
static const DWORD FORMATS[][7] = {
    {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0},
    {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0},
    {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000},
    {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000},
    {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0},
    {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
    {0x40, 0, 8, 0xe0, 0x1c, 0x3, 0},
    {0x60, 0, 8, 0, 0, 0, 0},
    {0x48, 0, 4, 0, 0, 0, 0},
    {0x840, 0, 1, 0, 0, 0, 0},
    {0x61, 0, 16, 0, 0, 0, 0xff00},
    {0x2, 0, 8, 0, 0, 0, 0},
    {0x20000, 0, 8, 0xff, 0, 0, 0},
    {0x20001, 0, 16, 0xff, 0, 0, 0xff00},
    {0x80000, 0, 16, 0xff, 0xff00, 0, 0},
    {0xc0000, 0, 32, 0xff, 0xff00, 0xff0000, 0},
    {0x4, 0x31545844, 0, 0, 0, 0, 0},
    {0x4, 0x33545844, 0, 0, 0, 0, 0},
    {0x4, 0x32595559, 0, 0, 0, 0, 0},
    {0x4, 0x32315659, 12, 0, 0, 0, 0},
    {0x4, 0x3231564e, 12, 0, 0, 0, 0},
    {0x240, 0, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x8041, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
};
static const DWORD DEPTHS[][7] = {
    {0x400, 0, 16, 0, 0xffff, 0, 0},
    {0x400, 0, 24, 0, 0xffffff, 0, 0},
    {0x400, 0, 32, 0, 0xffffff, 0, 0},
    {0x400, 0, 32, 0, 0xffffffff, 0, 0},
    {0x4400, 0, 32, 8, 0xffffff, 0xff000000, 0},
    {0x4400, 0, 16, 1, 0x7fff, 0x8000, 0},
    {0x400, 0, 16, 0, 0, 0, 0},
    {0x400, 0, 8, 0, 0xff, 0, 0},
    {0x400, 0, 15, 0, 0x7fff, 0, 0},
};

/* 数を、前に空白を置いて、上の桁の 0 を除いた 16 進で書く。 */
static void field(DWORD value) {
    char digits[10];
    DWORD at = 9;
    digits[9] = 0;
    do {
        digits[--at] = "0123456789abcdef"[value & 0xf];
        value >>= 4;
    } while (value != 0);
    digits[--at] = ' ';
    put(digits + at);
}

static void one(void) {
    static const DWORD SHOWN[] = {1, 2, 3, 4, 5, 6, 16, 19, 20, 21, 23, 26, 27, 28, 30};
    static DWORD got[31];
    struct wanted wanted = {HAS_CAPS | HAS_SIZE, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD root = chance(60) ? 0 : below(ROOT_COUNT);
    DWORD backs = below(4);
    DWORD size = below(sizeof SIZES / sizeof SIZES[0]);
    void *made = (void *)0x5a5a5a5a;
    HRESULT hr;
    DWORD i;
    DWORD depth;
    wanted.caps[0] = PICK(KINDS) | PICK(PLACES) | PICK(GROUPS);
    if (chance(8)) {
        wanted.caps[0] |= 1u << below(32);
    }
    /* Flip の連鎖のミップマップは、作れるが Release が Windows の中で落ちる。 */
    if ((wanted.caps[0] & MIPMAP) != 0) {
        wanted.caps[0] &= ~FLIP;
    }
    depth = (wanted.caps[0] & ZBUFFER) != 0;
    if (chance(25)) {
        wanted.caps[1] = PICK(MORE);
        if (chance(15)) {
            wanted.caps[1] |= PICK(MORE);
        }
    }
    if (chance(3)) {
        wanted.caps[2] = 1u << below(14);
    }
    wanted.width = SIZES[size][0];
    wanted.height = SIZES[size][1];
    wanted.count = PICK(COUNTS);
    if (chance(depth ? 80 : 45)) {
        const DWORD *format = chance(depth ? 95 : 3) ? PICK(DEPTHS) : PICK(FORMATS);
        wanted.flags |= HAS_FORMAT;
        for (i = 0; i < 7; i++) {
            wanted.format[i] = format[i];
        }
    }
    if (chance((wanted.caps[0] & FLIP) != 0 ? 80 : 4)) {
        wanted.flags |= HAS_BACKS;
    }
    if (chance((wanted.caps[0] & MIPMAP) != 0 ? 50 : 4)) {
        wanted.flags |= HAS_LEVELS;
    }
    if (chance(depth ? 40 : 3)) {
        wanted.flags |= HAS_DEPTH;
    }
    if (chance(5)) {
        wanted.flags |= 0x10000;
    }
    if (chance(5)) {
        wanted.flags |= 0x100000;
    }
    if (chance(6)) {
        wanted.flags ^= 1u << below(22);
    }
    if ((wanted.caps[0] & 0x200) != 0 && chance(80)) {
        wanted.flags &= ~(HAS_SIZE | HAS_FORMAT);
    }
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = wanted.flags;
    desc[2] = wanted.height;
    desc[3] = wanted.width;
    desc[5] = backs;
    desc[6] = wanted.count;
    desc[16] = 0x12345678;
    desc[17] = 0x12345678;
    desc[18] = 32;
    for (i = 0; i < 7; i++) {
        desc[19 + i] = wanted.format[i];
    }
    desc[26] = wanted.caps[0];
    if (root < 2) {
        desc[27] = wanted.caps[1];
        desc[28] = wanted.caps[2];
        desc[30] = 3;
    } else {
        wanted.caps[1] = 0;
        wanted.caps[2] = 0;
    }
    hr = ((CALL4)SLOT(dd[root], 6))(dd[root], desc, &made, NULL);
    put(ROOTS[root].name);
    field(wanted.caps[0]);
    field(wanted.caps[1]);
    field(wanted.caps[2]);
    field(wanted.flags);
    field(wanted.width);
    field(wanted.height);
    field(backs);
    field(wanted.count);
    field((wanted.flags & HAS_FORMAT) != 0 ? wanted.format[0] : 0);
    field(wanted.format[1]);
    field(wanted.format[2]);
    field(wanted.format[4]);
    field((DWORD)hr);
    if (hr == 0) {
        for (i = 0; i < 31; i++) {
            got[i] = 0;
        }
        got[0] = root < 2 ? 0x7c : 0x6c;
        ((CALL2)SLOT(made, 22))(made, got);
        put(" =");
        if ((got[26] & 0x200) != 0) {
            got[2] = 0;
            got[3] = 0;
            got[4] = 0;
        }
        for (i = 0; i < sizeof SHOWN / sizeof SHOWN[0]; i++) {
            field(got[SHOWN[i]]);
        }
        release(made);
    } else if (made != NULL) {
        field((DWORD)made);
    }
    put("\r\n");
}

void entry(void) {
    DWORD row;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddmany: start\r\n");
    open_all(EX);
    for (row = 0; row < ROWS; row++) {
        one();
    }
    end_all();
    put("ddmany: exit\r\n");
    ExitProcess(42);
}

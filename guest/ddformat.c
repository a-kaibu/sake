/*
 * CreateSurface の画素の形式: 作れる形式と、場所・種類ごとの答えと、作った面の記述。
 */
#include "ddmake.h"

#define CC(a, b, c, d) ((DWORD)(a) | (DWORD)(b) << 8 | (DWORD)(c) << 16 | (DWORD)(d) << 24)

static const DWORD FORMATS[][7] = {
    {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0},
    {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0},
    {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000},
    {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000},
    {0x40, 0, 16, 0xf00, 0xf0, 0xf, 0},
    {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0},
    {0x40, 0, 24, 0xff, 0xff00, 0xff0000, 0},
    {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x40, 0, 32, 0xff, 0xff00, 0xff0000, 0},
    {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
    {0x41, 0, 32, 0xff, 0xff00, 0xff0000, 0xff000000},
    {0x40, 0, 8, 0xe0, 0x1c, 0x3, 0},
    {0x41, 0, 16, 0xe0, 0x1c, 0x3, 0xff00},
    {0x60, 0, 8, 0, 0, 0, 0},
    {0x20, 0, 8, 0, 0, 0, 0},
    {0x48, 0, 4, 0, 0, 0, 0},
    {0x8, 0, 4, 0, 0, 0, 0},
    {0x840, 0, 1, 0, 0, 0, 0},
    {0x1040, 0, 2, 0, 0, 0, 0},
    {0x61, 0, 16, 0, 0, 0, 0xff00},
    {0x2, 0, 8, 0, 0, 0, 0},
    {0x20000, 0, 8, 0xff, 0, 0, 0},
    {0x20001, 0, 16, 0xff, 0, 0, 0xff00},
    {0x20001, 0, 8, 0xf, 0, 0, 0xf0},
    {0x80000, 0, 16, 0xff, 0xff00, 0, 0},
    {0xc0000, 0, 16, 0x1f, 0x3e0, 0xfc00, 0},
    {0xc0000, 0, 32, 0xff, 0xff00, 0xff0000, 0},
    {0x4, CC('D', 'X', 'T', '1'), 0, 0, 0, 0, 0},
    {0x4, CC('D', 'X', 'T', '2'), 0, 0, 0, 0, 0},
    {0x4, CC('D', 'X', 'T', '3'), 0, 0, 0, 0, 0},
    {0x4, CC('D', 'X', 'T', '4'), 0, 0, 0, 0, 0},
    {0x4, CC('D', 'X', 'T', '5'), 0, 0, 0, 0, 0},
    {0x4, CC('Y', 'U', 'Y', '2'), 16, 0, 0, 0, 0},
    {0x4, CC('Y', 'U', 'Y', '2'), 0, 0, 0, 0, 0},
    {0x4, CC('U', 'Y', 'V', 'Y'), 16, 0, 0, 0, 0},
    {0x4, CC('Y', 'V', '1', '2'), 12, 0, 0, 0, 0},
    {0x4, CC('N', 'V', '1', '2'), 12, 0, 0, 0, 0},
    {0x4, CC('Z', 'Z', 'Z', 'Z'), 0, 0, 0, 0, 0},
    {0, 0, 0, 0, 0, 0, 0},
    {0x40, 0, 0, 0, 0, 0, 0},
    {0x40, 0, 32, 0, 0, 0, 0},
    {0x40, 0, 16, 0, 0, 0, 0},
    {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
    {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x40, 7, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x44, CC('D', 'X', 'T', '1'), 32, 0xff0000, 0xff00, 0xff, 0},
    {0x240, 0, 32, 0xff0000, 0xff00, 0xff, 0},
    {0x8041, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
};

static const DWORD KINDS[] = {PLAIN | SYSTEM, PLAIN | VIDEO, TEXTURE | SYSTEM, TEXTURE | VIDEO, 0x2000 | PLAIN | SYSTEM, 0x2000 | PLAIN | VIDEO};

static void formats(DWORD root) {
    DWORD i;
    DWORD kind;
    DWORD k;
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        for (kind = 0; kind < sizeof KINDS / sizeof KINDS[0] + (root < 2); kind++) {
            struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
            if (kind < sizeof KINDS / sizeof KINDS[0]) {
                wanted.caps[0] = KINDS[kind];
            } else {
                wanted.caps[0] = TEXTURE;
                wanted.caps[1] = 0x10;
            }
            for (k = 0; k < 7; k++) {
                wanted.format[k] = FORMATS[i][k];
            }
            put(ROOTS[root].name);
            word("format", i);
            word("caps", wanted.caps[0]);
            only(root, &wanted);
        }
    }
}

/* 記述の大きさの欄の値ごと。 */
static void sizes(DWORD root) {
    static const DWORD SIZES[] = {0, 28, 31, 32, 33};
    DWORD i;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        void *made = (void *)0x5a5a5a5a;
        HRESULT hr;
        clear(root < 2 ? 0x7c : 0x6c);
        desc[1] = HAS_CAPS | HAS_SIZE | HAS_FORMAT;
        desc[2] = 8;
        desc[3] = 16;
        desc[18] = SIZES[i];
        desc[19] = 0x40;
        desc[21] = 16;
        desc[22] = 0xf800;
        desc[23] = 0x7e0;
        desc[24] = 0x1f;
        desc[26] = PLAIN | SYSTEM;
        hr = ((CALL4)SLOT(dd[root], 6))(dd[root], desc, &made, NULL);
        put(ROOTS[root].name);
        word("size", SIZES[i]);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            described(made, root);
            release(made);
        }
        put("\r\n");
    }
}

/* DXT の面の大きさ (4 の倍数でない辺)。 */
static void blocks(void) {
    static const DWORD SIZES[][2] = {{4, 4}, {5, 4}, {4, 5}, {1, 1}, {2, 2}, {8, 12}, {12, 8}};
    DWORD i;
    DWORD kind;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        for (kind = 0; kind < 4; kind++) {
            struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, SIZES[i][0], SIZES[i][1], 0, {KINDS[kind], 0, 0, 0}, {0x4, CC('D', 'X', 'T', '3'), 0, 0, 0, 0, 0}};
            put("blocks");
            word("size", SIZES[i][0] << 16 | SIZES[i][1]);
            word("caps", KINDS[kind]);
            only(0, &wanted);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddformat: start\r\n");
    open_all(EX);
    formats(0);
    formats(1);
    formats(3);
    sizes(0);
    sizes(3);
    blocks();
    end_all();
    put("ddformat: exit\r\n");
    ExitProcess(42);
}

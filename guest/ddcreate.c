/*
 * CreateSurface の性質 (DDSCAPS・DDSCAPS2) と記述の旗 (DDSD) の、一つずつの答えと作った面の記述。
 */
#include "ddmake.h"

static void row(DWORD root, const char *name, DWORD at) {
    put(ROOTS[root].name);
    put(" ");
    put(name);
    put(" ");
    put_hex(at);
}

static const struct wanted BASE = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};

/* DDSCAPS の一つのビットを、場所と種類の組へ足す。 */
static void caps_bits(DWORD root) {
    static const DWORD WITH[] = {0, SYSTEM, PLAIN | SYSTEM, PLAIN | VIDEO, TEXTURE | SYSTEM, TEXTURE | VIDEO};
    DWORD i;
    DWORD bit;
    for (i = 0; i < sizeof WITH / sizeof WITH[0]; i++) {
        for (bit = 0; bit < 32; bit++) {
            struct wanted wanted = BASE;
            /* 主面は画面の大きさなので、大きさを決めるここでは作らない (答えは下の primary)。 */
            wanted.caps[0] = WITH[i] | (1u << bit);
            row(root, "caps", wanted.caps[0]);
            only(root, &wanted);
        }
    }
}

/* DDSCAPS2 の後ろの三つの語の一つのビット。 */
static void more_caps(DWORD root) {
    static const DWORD WITH[] = {PLAIN | SYSTEM, TEXTURE, TEXTURE | SYSTEM, TEXTURE | VIDEO};
    DWORD i;
    DWORD which;
    DWORD bit;
    for (i = 0; i < sizeof WITH / sizeof WITH[0]; i++) {
        for (which = 1; which < 4; which++) {
            for (bit = 0; bit < 32; bit++) {
                struct wanted wanted = BASE;
                if (which == 3 && i != 0) {
                    continue;
                }
                wanted.caps[0] = WITH[i];
                wanted.caps[which] = 1u << bit;
                row(root, "with", WITH[i]);
                word("word", which);
                word("bit", wanted.caps[which]);
                only(root, &wanted);
            }
        }
    }
}

/* DDSD の旗を一つ足すか一つ外す。欄は 0 のまま。 */
static void desc_flags(DWORD root) {
    static const DWORD WITH[] = {PLAIN | SYSTEM, PLAIN | VIDEO, TEXTURE | SYSTEM};
    DWORD i;
    DWORD bit;
    for (i = 0; i < sizeof WITH / sizeof WITH[0]; i++) {
        for (bit = 0; bit < 32; bit++) {
            struct wanted wanted = BASE;
            wanted.caps[0] = WITH[i];
            wanted.flags ^= 1u << bit;
            row(root, "flags", wanted.flags);
            word("caps", WITH[i]);
            only(root, &wanted);
        }
    }
}

/* 主面へ足す一つのビットと、足す旗。 */
static void primary(DWORD root) {
    DWORD bit;
    for (bit = 0; bit < 32; bit++) {
        struct wanted wanted = BASE;
        wanted.flags = HAS_CAPS;
        wanted.caps[0] = 0x200u | (1u << bit);
        row(root, "primary", wanted.caps[0]);
        only(root, &wanted);
    }
    for (bit = 0; bit < 32; bit++) {
        struct wanted wanted = BASE;
        wanted.flags = HAS_CAPS ^ (1u << bit);
        wanted.caps[0] = 0x200u;
        row(root, "primary.flags", wanted.flags);
        only(root, &wanted);
    }
}

static void sizes(DWORD root) {
    static const DWORD SIZES[][2] = {{0, 8}, {16, 0}, {1, 1}, {3, 5}, {17, 33}, {2048, 1}, {2049, 1}, {1, 4096}, {16384, 1}, {16385, 1}, {1, 16385}, {32768, 1}, {65536, 1}, {1, 65536}, {0xffffffffu, 1}, {0x7fffffffu, 1}};
    static const DWORD WITH[] = {PLAIN | SYSTEM, PLAIN | VIDEO, TEXTURE | SYSTEM, TEXTURE | VIDEO};
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof WITH / sizeof WITH[0]; i++) {
        for (k = 0; k < sizeof SIZES / sizeof SIZES[0]; k++) {
            struct wanted wanted = BASE;
            wanted.width = SIZES[k][0];
            wanted.height = SIZES[k][1];
            wanted.caps[0] = WITH[i];
            row(root, "size", wanted.width);
            word("by", wanted.height);
            word("caps", WITH[i]);
            only(root, &wanted);
        }
    }
}

void entry(void) {
    static const DWORD ASKED[] = {0, 1, 3};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddcreate: start\r\n");
    open_all(EX);
    for (i = 0; i < sizeof ASKED / sizeof ASKED[0]; i++) {
        caps_bits(ASKED[i]);
        desc_flags(ASKED[i]);
        primary(ASKED[i]);
        sizes(ASKED[i]);
    }
    more_caps(0);
    more_caps(1);
    end_all();
    put("ddcreate: exit\r\n");
    ExitProcess(42);
}

/*
 * 画素の形式ごとの、塗るだけの Blt (DDBLT_COLORFILL・DDBLT_DEPTHFILL と、転送元の要らない ROP) の書く値。
 *
 * 面はシステムメモリで、色の面 (8・555・565・24・X8R8G8B8・A8R8G8B8 ビット) と深度の面 (16・24・32 ビット) を塗り、
 * 答えと画素を書く。深度の面から深度の面への転送も測る。
 */
#include "ddbits.h"

struct shape {
    const char *name;
    DWORD bits;
    DWORD flags;
    DWORD masks[4];
    DWORD caps;
};

static const struct shape SHAPES[] = {
    {"p8", 8, 0x60, {0, 0, 0, 0}, 0x840},
    {"x1r5g5b5", 16, 0x40, {0x7c00, 0x3e0, 0x1f, 0}, 0x840},
    {"a1r5g5b5", 16, 0x41, {0x7c00, 0x3e0, 0x1f, 0x8000}, 0x1800},
    {"a4r4g4b4", 16, 0x41, {0xf00, 0xf0, 0xf, 0xf000}, 0x1800},
    {"r5g6b5", 16, 0x40, {0xf800, 0x7e0, 0x1f, 0}, 0x840},
    {"r8g8b8", 24, 0x40, {0xff0000, 0xff00, 0xff, 0}, 0x840},
    {"x8r8g8b8", 32, 0x40, {0xff0000, 0xff00, 0xff, 0}, 0x840},
    {"a8r8g8b8", 32, 0x41, {0xff0000, 0xff00, 0xff, 0xff000000}, 0x1800},
    {"z16", 16, 0x400, {0, 0xffff, 0, 0}, 0x20800},
    {"z24", 32, 0x400, {0, 0xffffff, 0, 0}, 0x20800},
    {"z32", 32, 0x400, {0, 0xffffffff, 0, 0}, 0x20800},
};

struct paint {
    const char *name;
    DWORD flags;
    DWORD rop;
};

static const struct paint PAINTS[] = {
    {"color", 0x400, 0},
    {"depth", 0x2000000, 0},
    {"both", 0x2000400, 0},
    {"black", 0x20000, 0x42},
    {"white", 0x20000, 0xff0062},
    {"norop", 0x20000, 0},
};

static void *shaped(void *dd, const struct shape *shape, HRESULT *hr) {
    void *made = NULL;
    clear(desc, 31);
    desc[1] = 0x1007;
    desc[2] = HEIGHT;
    desc[3] = WIDTH;
    desc[18] = 32;
    desc[19] = shape->flags;
    desc[21] = shape->bits;
    desc[22] = shape->masks[0];
    desc[23] = shape->masks[1];
    desc[24] = shape->masks[2];
    desc[25] = shape->masks[3];
    desc[26] = shape->caps;
    *hr = ((CALL4)SLOT(dd, 6))(dd, desc, &made, NULL);
    return made;
}

void entry(void) {
    static RECT inner = {1, 1, 3, 2};
    void *dd = NULL;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddpaint: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, &dd, &IID_V7, NULL));
    line("level", (DWORD)((LEVEL)SLOT(dd, 20))(dd, NULL, 8));
    for (i = 0; i < sizeof SHAPES / sizeof SHAPES[0]; i++) {
        HRESULT hr;
        void *made = shaped(dd, &SHAPES[i], &hr);
        void *from;
        put(SHAPES[i].name);
        word("create", (DWORD)hr);
        put("\r\n");
        if (made == NULL) {
            continue;
        }
        for (k = 0; k < sizeof PAINTS / sizeof PAINTS[0]; k++) {
            DWORD part;
            for (part = 0; part < 2; part++) {
                bytes(made, SHAPES[i].bits, 0xc5, 0);
                clear(fx, 25);
                fx[2] = PAINTS[k].rop;
                fx[20] = 0x89abcdef;
                put("  ");
                put(PAINTS[k].name);
                put(part ? " inner" : " whole");
                word("hr", (DWORD)((BLT)SLOT(made, 5))(made, part ? &inner : NULL, NULL, NULL, PAINTS[k].flags, fx));
                bytes(made, SHAPES[i].bits, 0, 1);
                put("\r\n");
            }
        }
        from = shaped(dd, &SHAPES[i], &hr);
        bytes(from, SHAPES[i].bits, 0x31, 0);
        bytes(made, SHAPES[i].bits, 0xc5, 0);
        put("  copy");
        word("hr", (DWORD)((BLT)SLOT(made, 5))(made, NULL, from, NULL, 0, NULL));
        bytes(made, SHAPES[i].bits, 0, 1);
        put("\r\n");
        bytes(made, SHAPES[i].bits, 0xc5, 0);
        put("  fast");
        word("hr", (DWORD)((FAST)SLOT(made, 7))(made, 0, 0, from, NULL, 0));
        bytes(made, SHAPES[i].bits, 0, 1);
        put("\r\n");
        ((CALL1)SLOT(from, 2))(from);
        ((CALL1)SLOT(made, 2))(made);
    }
    ((CALL1)SLOT(dd, 2))(dd);
    put("ddpaint: exit\r\n");
    ExitProcess(42);
}

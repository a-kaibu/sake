/*
 * 作れる面の列挙 (EnumSurfaces の DDENUMSURFACES_CANBECREATED) の渡す記述。一つのゲストで全部を列挙すると性質試験で繰り返すには命令が多いので、
 * 記述を ddlistable・ddlistcaps・ddlistkind に分ける。
 */
#include "ddsearch.h"

/* `first` から `last` の前までの記述で作れる面の列挙。 */
static void creatable(DWORD root, DWORD first, DWORD last) {
    static const struct wanted ASKED[] = {
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x60, 0, 8, 0, 0, 0, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x4, 0x31545844, 0, 0, 0, 0, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {TEXTURE | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS | HAS_FORMAT, 0, 0, 0, {ZBUFFER | VIDEO, 0, 0, 0}, {0x400, 0, 16, 0, 0xffff, 0, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {PLAIN | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS, 0, 0, 0, {TEXTURE, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {TEXTURE | MIPMAP | COMPLEX | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {ZBUFFER | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {PLAIN | TEXTURE, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {0x100, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 0, 8, 0, {PLAIN, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 5000, 5000, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
    };
    DWORD i;
    DWORD k;
    for (i = first; i < last; i++) {
        clear(root < 2 ? 0x7c : 0x6c);
        desc[1] = ASKED[i].flags;
        desc[2] = ASKED[i].height;
        desc[3] = ASKED[i].width;
        if ((ASKED[i].flags & HAS_FORMAT) != 0) {
            desc[18] = 32;
            for (k = 0; k < 7; k++) {
                desc[19 + k] = ASKED[i].format[k];
            }
        }
        desc[26] = ASKED[i].caps[0];
        put(ROOTS[root].name);
        word("creatable", i);
        reset(4);
        search(root, 0x0a);
        put("\r\n");
        if (i < 2) {
            for (k = 0; k < size_count; k++) {
                put(" ");
                put_hex(sizes[k]);
            }
            put("\r\n");
        }
    }
}

/* 記述の `first` から `last` の前までを、IDirectDraw7 と古い記述の版で列挙する。 */
static void listable(const char *name, DWORD first, DWORD last) {
    DWORD root;
    put(name);
    put(": start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root += 3) {
        creatable(root, first, last);
    }
    end_all();
    put(name);
    put(": exit\r\n");
}

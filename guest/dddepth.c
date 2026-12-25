/*
 * 深度の面: 版ごとの作り方 (画素の形式と DDSD_ZBUFFERBITDEPTH)、作れる形式、作った面の記述、貼り付けられる組。
 */
#include "ddmake.h"

static const struct wanted BASE = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {ZBUFFER, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
static const DWORD PLACES[] = {SYSTEM, VIDEO, 0};

/* 深度の形式の候補: 旗・four_cc・深さ・ステンシルの深さ・深度のマスク・ステンシルのマスク・0。 */
static const DWORD FORMATS[][7] = {
    {0x400, 0, 16, 0, 0xffff, 0, 0},
    {0x400, 0, 24, 0, 0xffffff, 0, 0},
    {0x400, 0, 32, 0, 0xffffff, 0, 0},
    {0x400, 0, 32, 0, 0xffffff00, 0, 0},
    {0x400, 0, 32, 0, 0xffffffff, 0, 0},
    {0x4400, 0, 32, 8, 0xffffff, 0xff000000, 0},
    {0x4400, 0, 32, 8, 0xffffff00, 0xff, 0},
    {0x4400, 0, 16, 1, 0xfffe, 0x1, 0},
    {0x4400, 0, 16, 1, 0x7fff, 0x8000, 0},
    {0x4400, 0, 32, 4, 0xffffff, 0xf000000, 0},
    {0x400, 0, 16, 0, 0, 0, 0},
    {0x400, 0, 16, 0, 0xfffe, 0, 0},
    {0x400, 0, 8, 0, 0xff, 0, 0},
    {0x400, 0, 15, 0, 0x7fff, 0, 0},
    {0x4400, 0, 16, 0, 0xffff, 0, 0},
    {0x400, 0, 16, 0, 0xffff, 0, 1},
    {0x440, 0, 16, 0, 0xffff, 0, 0},
    {0x404, 0x36315a44, 16, 0, 0xffff, 0, 0},
    {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0},
};

static void formats(DWORD root) {
    DWORD i;
    DWORD place;
    DWORD k;
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        for (place = 0; place < 3; place++) {
            struct wanted wanted = BASE;
            wanted.flags |= HAS_FORMAT;
            wanted.caps[0] |= PLACES[place];
            for (k = 0; k < 7; k++) {
                wanted.format[k] = FORMATS[i][k];
            }
            put(ROOTS[root].name);
            word("format", i);
            word("place", PLACES[place]);
            only(root, &wanted);
        }
    }
}

static void depths(DWORD root) {
    static const DWORD DEPTHS[] = {0, 1, 8, 15, 16, 17, 24, 32, 33, 64};
    DWORD i;
    DWORD place;
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        for (place = 0; place < 3; place++) {
            struct wanted wanted = BASE;
            wanted.flags |= HAS_DEPTH;
            wanted.count = DEPTHS[i];
            wanted.caps[0] |= PLACES[place];
            put(ROOTS[root].name);
            word("depth", DEPTHS[i]);
            word("place", PLACES[place]);
            only(root, &wanted);
        }
    }
}

/* 深度の旗と形式の片方だけ、両方、他の種類との組。 */
static void mixed(DWORD root) {
    static const DWORD CAPS[] = {ZBUFFER | SYSTEM, ZBUFFER | PLAIN | SYSTEM, ZBUFFER | TEXTURE | SYSTEM, ZBUFFER | 0x2000 | SYSTEM, PLAIN | SYSTEM, TEXTURE | SYSTEM, SYSTEM};
    DWORD i;
    DWORD given;
    for (i = 0; i < sizeof CAPS / sizeof CAPS[0]; i++) {
        for (given = 0; given < 4; given++) {
            struct wanted wanted = BASE;
            wanted.caps[0] = CAPS[i];
            if ((given & 1) != 0) {
                DWORD k;
                wanted.flags |= HAS_FORMAT;
                for (k = 0; k < 7; k++) {
                    wanted.format[k] = FORMATS[0][k];
                }
            }
            if ((given & 2) != 0) {
                wanted.flags |= HAS_DEPTH;
                wanted.count = 16;
            }
            put(ROOTS[root].name);
            word("mixed", CAPS[i]);
            word("given", given);
            only(root, &wanted);
        }
    }
}

/* 貼り付け: 描画先の種類と深度の面の場所・大きさ・形式の組。 */
static void attaching(void) {
    static const DWORD TARGETS[] = {PLAIN | SYSTEM, PLAIN | VIDEO, 0x2000 | PLAIN | SYSTEM, 0x2000 | PLAIN | VIDEO, TEXTURE | SYSTEM, TEXTURE | VIDEO, 0x2000 | TEXTURE | VIDEO};
    static const DWORD SIZES[][2] = {{16, 8}, {32, 8}, {16, 16}, {8, 8}, {16, 4}};
    static const DWORD USED[] = {0, 1, 5};
    DWORD target;
    DWORD place;
    DWORD size;
    DWORD format;
    DWORD k;
    for (target = 0; target < sizeof TARGETS / sizeof TARGETS[0]; target++) {
        struct wanted wanted = BASE;
        void *drawn;
        wanted.caps[0] = TARGETS[target];
        if (make(0, &wanted, &drawn) != 0) {
            line("target", TARGETS[target]);
            continue;
        }
        for (place = 0; place < 2; place++) {
            for (format = 0; format < 3; format++) {
                for (size = 0; size < (format == 0 ? 5u : 1u); size++) {
                    struct wanted depth = BASE;
                    void *z;
                    HRESULT hr;
                    depth.flags |= HAS_FORMAT;
                    depth.caps[0] |= PLACES[place];
                    depth.width = SIZES[size][0];
                    depth.height = SIZES[size][1];
                    for (k = 0; k < 7; k++) {
                        depth.format[k] = FORMATS[USED[format]][k];
                    }
                    hr = make(0, &depth, &z);
                    put("attach");
                    word("to", TARGETS[target]);
                    word("place", PLACES[place]);
                    word("format", USED[format]);
                    word("size", SIZES[size][0] << 16 | SIZES[size][1]);
                    word("make", (DWORD)hr);
                    if (hr == 0) {
                        void *another;
                        word("hr", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, z));
                        word("refs", refs(z));
                        word("again", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, z));
                        word("refs", refs(z));
                        make(0, &depth, &another);
                        word("second", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, another));
                        word("refs", refs(another));
                        word("first", refs(z));
                        word("detach", (DWORD)((CALL3)SLOT(drawn, 8))(drawn, NULL, another));
                        word("detach", (DWORD)((CALL3)SLOT(drawn, 8))(drawn, NULL, z));
                        release(another);
                        release(z);
                    }
                    put("\r\n");
                }
            }
        }
        /* 深度でない面と、自分自身。 */
        {
            struct wanted other = BASE;
            void *color;
            other.caps[0] = PLAIN | SYSTEM;
            make(0, &other, &color);
            put("attach.other");
            word("to", TARGETS[target]);
            word("plain", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, color));
            word("self", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, drawn));
            word("null", (DWORD)((CALL2)SLOT(drawn, 3))(drawn, NULL));
            word("detach", (DWORD)((CALL3)SLOT(drawn, 8))(drawn, NULL, NULL));
            put("\r\n");
            release(color);
        }
        release(drawn);
    }
}

void entry(void) {
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dddepth: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        formats(root);
        depths(root);
        mixed(root);
    }
    attaching();
    end_all();
    put("dddepth: exit\r\n");
    ExitProcess(42);
}

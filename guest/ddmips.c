/*
 * ミップマップの連鎖と立方体の面: 作れる組、段の数、段ごとの記述、GetAttachedSurface の探し方、段に対する方法の答え。
 */
#include "ddmake.h"

static const struct wanted BASE = {HAS_CAPS | HAS_SIZE, 16, 16, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};

/* 段を DDSCAPS_MIPMAP で辿り、記述を書く。 */
static void levels(void *top, DWORD root) {
    void *at = top;
    DWORD level = 0;
    ((CALL1)SLOT(at, 1))(at);
    while (at != NULL && level < 20) {
        DWORD caps[4] = {MIPMAP, 0, 0, 0};
        void *next = NULL;
        put("   ");
        word("level", level);
        described(at, root);
        word("next", (DWORD)((CALL3)SLOT(at, 12))(at, caps, &next));
        word("left", release(at));
        put("\r\n");
        at = next;
        level++;
    }
}

static void chain(DWORD root, const struct wanted *wanted) {
    void *made;
    HRESULT hr = make(root, wanted, &made);
    put(ROOTS[root].name);
    word("flags", wanted->flags);
    word("size", wanted->width << 16 | wanted->height);
    word("count", wanted->count);
    word("caps", wanted->caps[0]);
    word("caps2", wanted->caps[1]);
    word("hr", (DWORD)hr);
    word("out", hr == 0 ? 0 : (DWORD)made);
    put("\r\n");
    if (hr == 0) {
        levels(made, root);
        release(made);
    }
}

static void combinations(DWORD root) {
    static const DWORD KINDS[] = {TEXTURE | MIPMAP | COMPLEX, TEXTURE | MIPMAP, TEXTURE | COMPLEX, MIPMAP | COMPLEX, MIPMAP, TEXTURE, PLAIN | MIPMAP | COMPLEX, COMPLEX};
    static const DWORD PLACES[] = {SYSTEM, VIDEO, 0};
    static const DWORD COUNTS[] = {0xffffffffu, 0, 1, 2, 5, 6};
    DWORD kind;
    DWORD place;
    DWORD i;
    for (kind = 0; kind < sizeof KINDS / sizeof KINDS[0]; kind++) {
        for (place = 0; place < 3; place++) {
            for (i = 0; i < sizeof COUNTS / sizeof COUNTS[0]; i++) {
                struct wanted wanted = BASE;
                wanted.caps[0] = KINDS[kind] | PLACES[place];
                if (COUNTS[i] != 0xffffffffu) {
                    wanted.flags |= HAS_LEVELS;
                    wanted.count = COUNTS[i];
                }
                chain(root, &wanted);
            }
        }
    }
}

static void shapes(DWORD root) {
    static const DWORD SIZES[][2] = {{1, 1}, {1, 16}, {16, 2}, {5, 3}, {24, 8}, {128, 32}};
    static const DWORD FORMATS[][6] = {{0x40, 0, 16, 0xf800, 0x7e0, 0x1f}, {0x60, 0, 8, 0, 0, 0}, {0x4, 0x31545844, 0, 0, 0, 0}};
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        struct wanted wanted = BASE;
        wanted.width = SIZES[i][0];
        wanted.height = SIZES[i][1];
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | SYSTEM;
        chain(root, &wanted);
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | VIDEO;
        chain(root, &wanted);
    }
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        struct wanted wanted = BASE;
        wanted.flags |= HAS_FORMAT;
        for (k = 0; k < 6; k++) {
            wanted.format[k] = FORMATS[i][k];
        }
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | SYSTEM;
        chain(root, &wanted);
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | VIDEO;
        chain(root, &wanted);
        wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX;
        if (root < 2) {
            wanted.caps[1] = 0x10;
            chain(root, &wanted);
        }
    }
}

/* GetAttachedSurface の求める性質の一つのビットずつと、二つの語。 */
static void asked(DWORD root, void *from, const char *name) {
    DWORD which;
    DWORD bit;
    for (which = 0; which < (root < 2 ? 4u : 1u); which++) {
        for (bit = 0; bit < 33; bit++) {
            DWORD caps[4] = {0, 0, 0, 0};
            void *got = (void *)0x5a5a5a5a;
            HRESULT hr;
            caps[which] = bit == 32 ? 0 : 1u << bit;
            hr = ((CALL3)SLOT(from, 12))(from, caps, &got);
            if (hr == 0 || bit == 32) {
                put("  ");
                put(name);
                word("word", which);
                word("bit", caps[which]);
                word("hr", (DWORD)hr);
                if (hr == 0) {
                    described(got, root);
                    release(got);
                } else {
                    word("out", (DWORD)got);
                }
                put("\r\n");
            }
        }
    }
}

static void pairs(DWORD root, void *from, const char *name, DWORD first, DWORD second) {
    DWORD caps[4] = {first, second, 0, 0};
    void *got = (void *)0x5a5a5a5a;
    HRESULT hr = ((CALL3)SLOT(from, 12))(from, caps, &got);
    put("  ");
    put(name);
    word("pair", first);
    word("and", second);
    word("hr", (DWORD)hr);
    if (hr == 0) {
        described(got, root);
        release(got);
    }
    put("\r\n");
}

static void searching(DWORD root) {
    struct wanted wanted = BASE;
    struct wanted small = BASE;
    void *top;
    void *middle;
    void *last;
    void *z;
    DWORD caps[4] = {TEXTURE, 0, 0, 0};
    put(ROOTS[root].name);
    put(" searching\r\n");
    wanted.flags |= HAS_LEVELS;
    wanted.count = 3;
    wanted.caps[0] = TEXTURE | MIPMAP | COMPLEX | SYSTEM;
    make(root, &wanted, &top);
    ((CALL3)SLOT(top, 12))(top, caps, &middle);
    ((CALL3)SLOT(middle, 12))(middle, caps, &last);
    asked(root, top, "top");
    asked(root, middle, "middle");
    asked(root, last, "last");
    pairs(root, top, "top", TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0);
    pairs(root, top, "top", TEXTURE | VIDEO, 0);
    pairs(root, top, "top", TEXTURE | ZBUFFER, 0);
    pairs(root, top, "top", TEXTURE, 0x10000);
    pairs(root, top, "top", TEXTURE, 0x200);
    /* 段の方法。 */
    line("  level.setpalette", (DWORD)((CALL2)SLOT(middle, 31))(middle, NULL));
    line("  level.addref", (DWORD)((CALL1)SLOT(middle, 1))(middle));
    line("  level.release", release(middle));
    line("  level.release", release(middle));
    line("  last.release", release(last));
    line("  top.release", release(top));
    /* 深度の面を付けた描画先。 */
    small.caps[0] = 0x2000 | PLAIN | SYSTEM;
    make(root, &small, &top);
    small.caps[0] = ZBUFFER | SYSTEM;
    if (root < 2) {
        small.flags |= HAS_FORMAT;
        small.format[0] = 0x400;
        small.format[2] = 16;
        small.format[4] = 0xffff;
    } else {
        small.flags |= HAS_DEPTH;
        small.count = 16;
    }
    make(root, &small, &z);
    line("  attach", (DWORD)((CALL2)SLOT(top, 3))(top, z));
    asked(root, top, "target");
    asked(root, z, "depth");
    release(z);
    release(top);
    /* Flip の連鎖。 */
    small = BASE;
    small.flags |= HAS_BACKS;
    small.caps[0] = FLIP | COMPLEX | PLAIN | SYSTEM;
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = small.flags;
    desc[2] = 16;
    desc[3] = 16;
    desc[5] = 2;
    desc[26] = small.caps[0];
    line("  flip", (DWORD)((CALL4)SLOT(dd[root], 6))(dd[root], desc, &top, NULL));
    caps[0] = FLIP;
    ((CALL3)SLOT(top, 12))(top, caps, &middle);
    ((CALL3)SLOT(middle, 12))(middle, caps, &last);
    asked(root, top, "front");
    asked(root, middle, "back");
    asked(root, last, "third");
    release(last);
    release(middle);
    release(top);
}

static HRESULT WINAPI face_seen(void *surface, void *seen_desc, void *context) {
    const DWORD *words = seen_desc;
    (void)context;
    put("    seen");
    word("size", words[3] << 16 | words[2]);
    word("caps", words[26]);
    word("caps2", words[27]);
    word("release", release(surface));
    put("\r\n");
    return 1;
}

static void cubes(DWORD root) {
    static const DWORD FACES2[] = {0x200, 0x400, 0x600, 0x200 | 0x400, 0x200 | 0x800, 0x200 | 0xfc00, 0x200 | 0xa400};
    static const DWORD KINDS[] = {TEXTURE | COMPLEX | SYSTEM, TEXTURE | COMPLEX | VIDEO, TEXTURE | SYSTEM, TEXTURE | COMPLEX | MIPMAP | SYSTEM, COMPLEX | SYSTEM};
    DWORD i;
    DWORD k;
    for (k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++) {
        for (i = 0; i < sizeof FACES2 / sizeof FACES2[0]; i++) {
            struct wanted wanted = BASE;
            void *made;
            DWORD bit;
            wanted.caps[0] = KINDS[k];
            wanted.caps[1] = FACES2[i];
            put(ROOTS[root].name);
            put(" cube");
            word("caps", wanted.caps[0]);
            word("caps2", wanted.caps[1]);
            if (made_row(root, &wanted, &made) != 0) {
                continue;
            }
            line("   enum", (DWORD)((CALL3)SLOT(made, 9))(made, NULL, (void *)face_seen));
            for (bit = 0x400; bit <= 0x8000; bit <<= 1) {
                pairs(root, made, "cube", 0, bit);
                pairs(root, made, "cube", 0, 0x200 | bit);
            }
            release(made);
        }
    }
    {
        struct wanted wanted = BASE;
        wanted.caps[0] = KINDS[0];
        wanted.caps[1] = 0x200 | 0xfc00;
        wanted.width = 8;
        put(ROOTS[root].name);
        put(" cube.oblong");
        only(root, &wanted);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddmips: start\r\n");
    open_all(EX);
    combinations(0);
    combinations(3);
    shapes(0);
    shapes(3);
    searching(0);
    searching(1);
    searching(3);
    cubes(0);
    cubes(1);
    end_all();
    put("ddmips: exit\r\n");
    ExitProcess(42);
}

/*
 * EnumSurfaces の記述の能力の語ごとの誤りと、キーの種類ごとの照合と、連なった面 (ミップマップ・バックバッファ) の並び。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *ENUM)(void *self, DWORD flags, void *desc, void *context, void *call);

static DWORD called;
static DWORD shown;

static HRESULT WINAPI listed(void *surface, void *seen_desc, void *context) {
    const DWORD *words = seen_desc;
    (void)context;
    called++;
    if (called <= shown) {
        put(" [");
        put(surface == NULL ? "null" : "made");
        word("flags", words[1]);
        /* 主面の大きさは画面で決まるので書かない。 */
        if ((words[26] & 0x200) == 0) {
            word("size", words[3] << 16 | words[2]);
        }
        word("count", words[5]);
        word("levels", words[6]);
        word("form", words[19]);
        word("bits", words[21]);
        word("caps", words[26]);
        if (words[0] == 0x7c) {
            word("faces", words[27]);
        }
        put("]");
    }
    if (surface != NULL) {
        release(surface);
        return 1;
    }
    /* 作れる面の列挙の長さは、つないだ画面の数で変わるので、初めの分だけで止める。 */
    return 1;
}

static void search(DWORD root, DWORD flags, DWORD most) {
    HRESULT hr;
    called = 0;
    shown = most;
    hr = ((ENUM)SLOT(dd[root], 9))(dd[root], flags, desc, NULL, (void *)listed);
    word("hr", (DWORD)hr);
    /* 作れる面の列挙の長さは、つないだ画面の数で変わる。 */
    if (shown != 0 && called > shown) {
        put(" and more");
    } else {
        word("calls", called);
    }
}

/* 能力の語の一つずつのビット。大きさは決めておく。 */
static void caps(DWORD root) {
    DWORD at;
    DWORD bit;
    for (at = 26; at < (root < 2 ? 29u : 27u); at++) {
        for (bit = 0; bit < 32; bit++) {
            DWORD with;
            put(ROOTS[root].name);
            word("word", at);
            word("bit", 1u << bit);
            for (with = 0; with < 2; with++) {
                clear(root < 2 ? 0x7c : 0x6c);
                desc[1] = HAS_CAPS | HAS_SIZE;
                desc[2] = 16;
                desc[3] = 16;
                desc[26] = with == 1 ? TEXTURE : 0;
                desc[at] |= 1u << bit;
                put(" /");
                search(root, 0x12, 0);
                put(" /");
                search(root, 0x0a, 0);
            }
            put("\r\n");
        }
    }
}

/* キーの種類ごとに決めて、種類ごとに照らす。 */
static void keys(DWORD root) {
    static const struct wanted MADE = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    static const DWORD KINDS[] = {1, 2, 4, 8, 0x10};
    static const DWORD FLAGS[] = {0x2000, 0x4000, 0x8000, 0x10000};
    DWORD kind;
    DWORD which;
    DWORD value;
    for (kind = 0; kind < 5; kind++) {
        DWORD key[2] = {5, 5};
        void *made;
        make(root, &MADE, &made);
        put(ROOTS[root].name);
        word("set", KINDS[kind]);
        word("hr", (DWORD)((CALL3)SLOT(made, 29))(made, (void *)KINDS[kind], key));
        put("\r\n");
        for (which = 0; which < 4; which++) {
            for (value = 0; value < 4; value++) {
                put("  key");
                word("flag", FLAGS[which]);
                word("low", (value & 1) * 5);
                word("high", (value >> 1) * 5);
                clear(root < 2 ? 0x7c : 0x6c);
                desc[1] = FLAGS[which];
                desc[10 + 2 * which] = (value & 1) * 5;
                desc[11 + 2 * which] = (value >> 1) * 5;
                search(root, 0x12, 0);
                put("\r\n");
            }
        }
        release(made);
    }
}

/* 連なった面を作り、全ての面を並べる。 */
static void chains(DWORD root) {
    static const struct wanted MADE[] = {
        {HAS_CAPS | HAS_SIZE | HAS_LEVELS, 8, 8, 3, {TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_BACKS, 8, 8, 0, {PLAIN | FLIP | COMPLEX | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_LEVELS, 8, 8, 2, {TEXTURE | MIPMAP | COMPLEX | SYSTEM, 0xfe00, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
    };
    void *made[4];
    void *plain;
    DWORD i;
    DWORD k;
    static const struct wanted PLAINS = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    for (i = 0; i < 4; i++) {
        struct wanted wanted = MADE[i];
        HRESULT hr;
        if (root >= 2 && wanted.caps[1] != 0) {
            continue;
        }
        put(ROOTS[root].name);
        word("chain", i);
        clear(0x7c);
        if ((wanted.flags & HAS_BACKS) != 0) {
            /* DDSD_BACKBUFFERCOUNT の欄は make の扱わない欄なので、ここで作る。 */
            clear(root < 2 ? 0x7c : 0x6c);
            desc[1] = wanted.flags;
            desc[2] = 8;
            desc[3] = 8;
            desc[5] = 2;
            desc[26] = wanted.caps[0];
            hr = ((CALL4)SLOT(dd[root], 6))(dd[root], desc, &made[i], NULL);
        } else {
            hr = make(root, &wanted, &made[i]);
        }
        word("made", (DWORD)hr);
        make(root, &PLAINS, &plain);
        clear(root < 2 ? 0x7c : 0x6c);
        search(root, 0x11, 16);
        for (k = 0; k < 2; k++) {
            clear(root < 2 ? 0x7c : 0x6c);
            desc[1] = HAS_SIZE;
            desc[2] = 4;
            desc[3] = 4;
            put(" /");
            search(root, k == 0 ? 0x12 : 0x14, 16);
        }
        put("\r\n");
        release(plain);
        if (hr == 0) {
            release(made[i]);
        }
    }
}

/* 作れる面の列挙の形式。 */
static void forms(DWORD root) {
    static const DWORD FORMS[][7] = {
        {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0},
        {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000},
        {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000},
        {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0},
        {0x40, 0, 32, 0xff, 0xff00, 0xff0000, 0},
        {0x48, 0, 4, 0, 0, 0, 0},
        {0x4, 0x32595559, 0, 0, 0, 0, 0},
        {0x4, 0x33545844, 0, 0, 0, 0, 0},
        {0x44, 0x33545844, 0, 0, 0, 0, 0},
        {0x2, 0, 8, 0, 0, 0, 0xff},
        {0x20000, 0, 8, 0xff, 0, 0, 0},
        {0x80000, 0, 16, 0xff, 0xff00, 0, 0},
        {0x400, 0, 16, 0, 0xffff, 0, 0},
        {0x440, 0, 16, 0, 0xffff, 0, 0},
    };
    static const DWORD CAPS[] = {0, PLAIN | SYSTEM, TEXTURE | SYSTEM, PLAIN | VIDEO, TEXTURE | VIDEO, 0x2000 | PLAIN | VIDEO, ZBUFFER | SYSTEM};
    DWORD i;
    DWORD k;
    DWORD at;
    for (i = 0; i < sizeof FORMS / sizeof FORMS[0]; i++) {
        for (k = 0; k < sizeof CAPS / sizeof CAPS[0]; k++) {
            clear(root < 2 ? 0x7c : 0x6c);
            desc[1] = HAS_CAPS | HAS_SIZE | HAS_FORMAT;
            desc[2] = 8;
            desc[3] = 8;
            desc[18] = 32;
            for (at = 0; at < 7; at++) {
                desc[19 + at] = FORMS[i][at];
            }
            desc[26] = CAPS[k];
            put(ROOTS[root].name);
            word("form", i);
            word("caps", CAPS[k]);
            search(root, 0x0a, 5);
            put("\r\n");
        }
    }
}

void entry(void) {
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfound: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root += 3) {
        caps(root);
        keys(root);
        chains(root);
        forms(root);
    }
    end_all();
    put("ddfound: exit\r\n");
    ExitProcess(42);
}

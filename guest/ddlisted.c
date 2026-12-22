/*
 * EnumSurfaces の探す旗と記述の照らし方、Lock の受ける記述の大きさ、GetDeviceIdentifier の書く範囲。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *ENUM)(void *self, DWORD flags, void *desc, void *context, void *call);
typedef HRESULT(WINAPI *LOCK)(void *self, void *rect, void *desc, DWORD flags, HANDLE event);

static DWORD called;

static HRESULT WINAPI listed(void *surface, void *seen_desc, void *context) {
    const DWORD *words = seen_desc;
    (void)context;
    called++;
    if (surface == NULL && called > 12) {
        return 0;
    }
    put(" [");
    if (surface == NULL) {
        put("null");
    } else {
        put_hex((DWORD)release(surface));
    }
    word("flags", words[1]);
    word("size", words[3] << 16 | words[2]);
    word("bits", words[21]);
    word("caps", words[26]);
    put("]");
    /* 作れる面の列挙の長さは、つないだ画面の数で変わるので、初めの分だけを書いて止めようとする (実機は止まらない)。 */
    return surface != NULL || called < 12;
}

static void search(DWORD root, DWORD flags, const char *name, const struct wanted *wanted) {
    HRESULT hr;
    DWORD i;
    put(ROOTS[root].name);
    word("flags", flags);
    put(" ");
    put(name);
    called = 0;
    if (wanted != NULL) {
        clear(root < 2 ? 0x7c : 0x6c);
        desc[1] = wanted->flags;
        desc[2] = wanted->height;
        desc[3] = wanted->width;
        if ((wanted->flags & HAS_FORMAT) != 0) {
            desc[18] = 32;
            for (i = 0; i < 7; i++) {
                desc[19 + i] = wanted->format[i];
            }
        }
        desc[26] = wanted->caps[0];
    }
    hr = ((ENUM)SLOT(dd[root], 9))(dd[root], flags, wanted == NULL ? NULL : desc, NULL, (void *)listed);
    word("hr", (DWORD)hr);
    if (called > 12) {
        put(" past the cancel");
    } else {
        word("calls", called);
    }
    put("\r\n");
}

static void enumerated(DWORD root) {
    static const struct wanted MADE[] = {
        {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 32, 32, 0, {TEXTURE | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {PLAIN | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    };
    static const struct wanted ASKED[] = {
        {0, 0, 0, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {PLAIN, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS, 0, 0, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_SIZE, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {0x4, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}},
        {HAS_FORMAT, 0, 0, 0, {0, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
        {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {PLAIN | VIDEO, 0, 0, 0}, {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    };
    static const char *const NAMES[] = {"empty", "plain", "video", "plain.system", "size", "width", "plain.sized", "format", "all"};
    void *made[3];
    DWORD i;
    DWORD flags;
    for (i = 0; i < 3; i++) {
        make(root, &MADE[i], &made[i]);
    }
    for (flags = 0; flags < 0x40; flags++) {
        search(root, flags, "null", NULL);
    }
    for (i = 6; i < 32; i++) {
        search(root, 0x11 | 1u << i, "null", NULL);
    }
    for (i = 0; i < sizeof ASKED / sizeof ASKED[0]; i++) {
        search(root, 0x11, NAMES[i], &ASKED[i]);
        search(root, 0x12, NAMES[i], &ASKED[i]);
        search(root, 0x14, NAMES[i], &ASKED[i]);
        /* 大きさを決めずに形式を決めた、作れる面の列挙は、何万回も呼ぶので ddsearch.c に任せる。 */
        if (ASKED[i].flags != HAS_FORMAT) {
            search(root, 0x0a, NAMES[i], &ASKED[i]);
        }
        search(root, 0x09, NAMES[i], &ASKED[i]);
        search(root, 0x0c, NAMES[i], &ASKED[i]);
    }
    for (i = 0; i < 3; i++) {
        release(made[i]);
    }
}

static void lock_sizes(DWORD root) {
    static const DWORD SIZES[] = {0, 4, 0x6b, 0x6c, 0x6d, 0x70, 0x7b, 0x7c, 0x7d, 0x80, 0xffffffffu};
    static const struct wanted wanted = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    static DWORD got[40];
    void *made;
    DWORD i;
    DWORD k;
    make(root, &wanted, &made);
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        HRESULT hr;
        DWORD last = 0;
        for (k = 0; k < 40; k++) {
            got[k] = 0x5a5a5a5a;
        }
        got[0] = SIZES[i];
        hr = ((LOCK)SLOT(made, 25))(made, NULL, got, 1, NULL);
        for (k = 1; k < 40; k++) {
            if (got[k] != 0x5a5a5a5a) {
                last = k;
            }
        }
        put(ROOTS[root].name);
        word("lock.size", SIZES[i]);
        word("hr", (DWORD)hr);
        word("size", got[0]);
        word("last", last);
        if (hr == 0) {
            word("unlock", (DWORD)((CALL2)SLOT(made, 32))(made, NULL));
        }
        put("\r\n");
    }
    line("  null", (DWORD)((LOCK)SLOT(made, 25))(made, NULL, NULL, 1, NULL));
    release(made);
}

static void identifier(DWORD root) {
    static DWORD got[300];
    DWORD k;
    DWORD last = 0;
    HRESULT hr;
    for (k = 0; k < 300; k++) {
        got[k] = 0x5a5a5a5a;
    }
    hr = ((CALL3)SLOT(dd[root], 27))(dd[root], got, NULL);
    for (k = 0; k < 300; k++) {
        if (got[k] != 0x5a5a5a5a) {
            last = k;
        }
    }
    put(ROOTS[root].name);
    word("identifier", (DWORD)hr);
    word("last", last);
    put("\r\n");
}

void entry(void) {
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddlisted: start\r\n");
    open_all(EX);
    enumerated(0);
    enumerated(3);
    for (root = 0; root < ROOT_COUNT; root++) {
        lock_sizes(root);
    }
    identifier(0);
    identifier(1);
    end_all();
    put("ddlisted: exit\r\n");
    ExitProcess(42);
}

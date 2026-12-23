/*
 * 面の五つの版の AddAttachedSurface・DeleteAttachedSurface: 深度の面でない面も含む、付けられる組と、付けた後の参照の数・列挙・検索・外し方。
 *
 * 面はどれもシステムメモリに置くので、表示のドライバーに依らない。
 */
#include "ddpix.h"

typedef DWORD(WINAPI *SEEN)(void *surface, void *described, void *context);
typedef HRESULT(WINAPI *ENUM_ATTACHED)(void *self, void *context, SEEN call);

enum kind { COLOR, OTHER_FORMAT, OTHER_SIZE, TEXTURED, HALF_TEXTURED, TARGET, DEPTH, KIND_COUNT };

static const struct {
    const char *name;
    DWORD caps;
    DWORD width;
    DWORD height;
    struct form form;
} KINDS[KIND_COUNT] = {
    {"color", PLAIN | SYSTEM, 16, 8, IS_RGB565},
    {"format", PLAIN | SYSTEM, 16, 8, IS_RGB32},
    {"size", PLAIN | SYSTEM, 8, 8, IS_RGB565},
    {"texture", TEXTURE | SYSTEM, 16, 8, IS_RGB565},
    {"half", TEXTURE | SYSTEM, 8, 4, IS_RGB565},
    {"target", PLAIN | SYSTEM | 0x2000u, 16, 8, IS_RGB565},
    {"depth", ZBUFFER | SYSTEM, 16, 8, {"z16", {0x400, 0, 16, 0, 0xffff, 0, 0}}},
};

static void *ours[3];
static DWORD face;

static void *of(enum kind kind) {
    void *whole = made(&KINDS[kind].form, KINDS[kind].caps, KINDS[kind].width, KINDS[kind].height);
    void *asked = NULL;
    ask(whole, face, &asked);
    release(whole);
    return asked;
}

static DWORD which(void *surface) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        if (ours[i] == surface) {
            return i + 1;
        }
    }
    return 9;
}

static DWORD WINAPI list(void *surface, void *described, void *context) {
    (void)described;
    (void)context;
    word("listed", which(surface));
    release(surface);
    return 1;
}

static DWORD attach(DWORD to, DWORD from) {
    return (DWORD)((CALL2)SLOT(ours[to], 3))(ours[to], ours[from]);
}

static DWORD detach(DWORD to, void *from) {
    return (DWORD)((CALL3)SLOT(ours[to], 8))(ours[to], NULL, from);
}

static void counts_of(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        if (ours[i] != NULL) {
            word("refs", refs(ours[i]));
        }
    }
}

static void lists(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        if (ours[i] != NULL) {
            word("enum", (DWORD)((ENUM_ATTACHED)SLOT(ours[i], 9))(ours[i], NULL, list));
        }
    }
}

static void sought(DWORD caps) {
    DWORD wanted[4] = {0, 0, 0, 0};
    void *found = NULL;
    wanted[0] = caps;
    word("get", (DWORD)((CALL3)SLOT(ours[0], 12))(ours[0], wanted, &found));
    if (found != NULL) {
        word("found", which(found));
        release(found);
    }
}

/* 手放した面。無くなったなら忘れる。 */
static void dropped(DWORD at) {
    DWORD left = release(ours[at]);
    word("left", left);
    if (left == 0) {
        ours[at] = NULL;
    }
}

static void done(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        if (ours[i] != NULL) {
            word("end", release(ours[i]));
            ours[i] = NULL;
        }
    }
    put("\r\n");
}

static void pair(enum kind to, enum kind from) {
    put(FACES[face].name);
    put(" ");
    put(KINDS[to].name);
    put("<");
    put(KINDS[from].name);
    ours[0] = of(to);
    ours[1] = of(from);
    word("hr", attach(0, 1));
    counts_of();
    lists();
    sought(KINDS[from].caps & ~SYSTEM);
    sought(SYSTEM);
    word("again", attach(0, 1));
    word("off", detach(0, ours[1]));
    counts_of();
    word("off", detach(0, ours[1]));
    done();
}

/* 二つを付けた面、鎖になった面、付けたままの解放。 */
static void several(void) {
    put(FACES[face].name);
    put(" two");
    ours[0] = of(COLOR);
    ours[1] = of(COLOR);
    ours[2] = of(COLOR);
    word("hr", attach(0, 1));
    word("hr", attach(0, 2));
    counts_of();
    lists();
    sought(PLAIN);
    word("off", detach(0, NULL));
    counts_of();
    lists();
    word("hr", attach(0, 1));
    word("hr", attach(1, 2));
    counts_of();
    lists();
    word("off", detach(1, NULL));
    counts_of();
    done();
    put(FACES[face].name);
    put(" depth");
    ours[0] = of(TARGET);
    ours[1] = of(COLOR);
    ours[2] = of(DEPTH);
    word("hr", attach(0, 1));
    word("hr", attach(0, 2));
    counts_of();
    lists();
    sought(ZBUFFER);
    word("off", detach(0, NULL));
    counts_of();
    lists();
    done();
    put(FACES[face].name);
    put(" kept");
    ours[0] = of(COLOR);
    ours[1] = of(COLOR);
    word("hr", attach(0, 1));
    dropped(1);
    lists();
    dropped(0);
    ours[1] = NULL;
    done();
    put("  then");
    ours[0] = of(COLOR);
    ours[1] = of(COLOR);
    word("hr", attach(0, 1));
    dropped(0);
    counts_of();
    lists();
    done();
}

/* 自分自身と、互いに付ける輪。輪は Windows が壊れうるので、最後に測る。 */
static void rings(void) {
    put(FACES[face].name);
    put(" self");
    ours[0] = of(COLOR);
    word("hr", attach(0, 0));
    counts_of();
    put("\r\n ");
    ours[1] = of(COLOR);
    word("hr", attach(0, 1));
    word("back", attach(1, 0));
    counts_of();
    lists();
    put("\r\n ");
    word("off", detach(1, NULL));
    word("off", detach(0, NULL));
    counts_of();
    done();
}

void entry(void) {
    DWORD to;
    DWORD from;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddattach: start\r\n");
    open_all(EX);
    for (face = 1; face < ALL_FACES; face++) {
        for (to = 0; to < KIND_COUNT; to++) {
            for (from = 0; from < KIND_COUNT; from++) {
                pair((enum kind)to, (enum kind)from);
            }
        }
        several();
    }
    for (face = ALL_FACES - 1; face > 0; face--) {
        rings();
    }
    end_all();
    put("ddattach: exit\r\n");
    ExitProcess(42);
}

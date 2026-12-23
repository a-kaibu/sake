/*
 * DirectDraw から作った物が、どの版の IDirectDraw の参照を幾つ持つか、面どうしの問い合わせがどの版の面を返すか。
 *
 * 四つの版 (7・4・2・1) のそれぞれから、面 (場所と種類ごと)・複製・色表・クリッパ・IDirect3D を作り、作った後と手放した後の
 * 四つの版の参照の数を書く。GetAttachedSurface・EnumAttachedSurfaces・EnumSurfaces・GetGDISurface・GetSurfaceFromDC
 * の返す面は、番地でなく版の番号で書く。最後に、面が生きている間に DirectDraw を手放す順も測る。
 */
#include "ddroots.h"

IMPORT HRESULT WINAPI GetSurfaceFromDC(HANDLE dc, void **surface, HANDLE *device);

typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const void *entries, void **out, void *outer);
typedef HRESULT(WINAPI *MAKE_CLIPPER)(void *self, DWORD flags, void **out, void *outer);
typedef HRESULT(WINAPI *ENUM)(void *self, DWORD flags, void *desc, void *context, void *call);
typedef HRESULT(WINAPI *DUPLICATE)(void *self, void *from, void **out);

#define COMPLEX 0x8u
#define SYSTEM 0x800u
#define TEXTURE 0x1000u
#define MIPMAP 0x400000u
#define ZBUFFER 0x20000u

static const DWORD VERSIONS[] = {0, 1, 2, 3, 4, 7};

struct shape {
    const char *name;
    DWORD caps;
    DWORD caps2;
};

static const struct shape SHAPES[] = {
    {"sys.plain", 0x40 | SYSTEM, 0},
    {"vid.plain", 0x4040, 0},
    {"plain", 0x40, 0},
    {"sys.3d", 0x2040 | SYSTEM, 0},
    {"vid.3d", 0x6040, 0},
    {"sys.texture", TEXTURE | SYSTEM, 0},
    {"vid.texture", TEXTURE | 0x4000, 0},
    {"texture", TEXTURE, 0},
    {"managed", TEXTURE, 0x10},
    {"d3dmanaged", TEXTURE, 0x20},
    {"sys.mipmap", TEXTURE | SYSTEM | MIPMAP | COMPLEX, 0},
    {"vid.mipmap", TEXTURE | 0x4000 | MIPMAP | COMPLEX, 0},
    {"sys.z", ZBUFFER | SYSTEM, 0},
    {"vid.z", ZBUFFER | 0x4000, 0},
    {"primary", 0x200, 0},
};

/* 面の番地がどの版のものか (1・2・3・4・7)。 */
static DWORD version_of(void *surface) {
    DWORD face;
    if (surface == NULL) {
        return 0;
    }
    for (face = 1; face < ALL_FACES; face++) {
        void *got;
        if (ask(surface, face, &got) == 0) {
            release(got);
            if (got == surface) {
                return VERSIONS[face];
            }
        }
    }
    return 0xffffffffu;
}

static HRESULT make(DWORD root, const struct shape *shape, void **made) {
    clear(root < 2 ? 0x7c : 0x6c);
    if (shape->caps == 0x200) {
        desc[1] = 1;
    } else {
        desc[1] = 7;
        desc[2] = 16;
        desc[3] = 16;
    }
    if ((shape->caps & MIPMAP) != 0) {
        desc[1] |= 0x20000;
        desc[6] = 3;
    }
    if ((shape->caps & ZBUFFER) != 0) {
        if (root < 2) {
            desc[1] |= 0x1000;
            desc[18] = 32;
            desc[19] = 0x400;
            desc[21] = 16;
            desc[23] = 0xffff;
        } else {
            desc[1] |= 0x40;
            desc[6] = 16;
        }
    }
    desc[26] = shape->caps;
    if (root < 2) {
        desc[27] = shape->caps2;
    }
    *made = NULL;
    return ((CALL4)SLOT(dd[root], 6))(dd[root], desc, made, NULL);
}

static void shape_row(DWORD root, const struct shape *shape) {
    void *made;
    void *copy = NULL;
    HRESULT hr;
    open_all(EX);
    put(ROOTS[root].name);
    put(" ");
    put(shape->name);
    counts("before");
    hr = make(root, shape, &made);
    word("hr", (DWORD)hr);
    counts("made");
    if (hr == 0) {
        word("version", version_of(made));
        hr = ((DUPLICATE)SLOT(dd[root], 7))(dd[root], made, &copy);
        word("copy", (DWORD)hr);
        counts("copied");
        if (hr == 0) {
            word("version", version_of(copy));
            word("release", release(copy));
        }
        counts("one");
        word("release", release(made));
    }
    counts("after");
    close_all();
}

static void others(DWORD root) {
    static const DWORD palettes[] = {0x4, 0x44, 0x1, 0x100, 0x200};
    static DWORD entries[256];
    void *made;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < sizeof palettes / sizeof palettes[0]; i++) {
        open_all(EX);
        put(ROOTS[root].name);
        word("palette", palettes[i]);
        hr = ((MAKE_PALETTE)SLOT(dd[root], 5))(dd[root], palettes[i], entries, &made, NULL);
        word("hr", (DWORD)hr);
        counts("made");
        if (hr == 0) {
            word("release", release(made));
        }
        counts("after");
        close_all();
    }
    open_all(EX);
    put(ROOTS[root].name);
    put(" clipper");
    hr = ((MAKE_CLIPPER)SLOT(dd[root], 4))(dd[root], 0, &made, NULL);
    word("hr", (DWORD)hr);
    counts("made");
    if (hr == 0) {
        word("release", release(made));
    }
    counts("after");
    close_all();
}

static HRESULT WINAPI attached_seen(void *surface, void *seen_desc, void *context) {
    (void)context;
    put("    seen");
    word("version", version_of(surface));
    word("size", *(DWORD *)seen_desc);
    word("release", release(surface));
    put("\r\n");
    return 1;
}

/* 版ごとの GetAttachedSurface と EnumAttachedSurfaces、AddAttachedSurface した面の返り。 */
static void attached(DWORD root) {
    static const struct shape mipmap = {"mipmap", TEXTURE | SYSTEM | MIPMAP | COMPLEX, 0};
    static const struct shape plain = {"plain", 0x40 | SYSTEM, 0};
    static const struct shape z = {"z", ZBUFFER | SYSTEM, 0};
    void *made;
    void *depth;
    void *target;
    DWORD face;
    DWORD other;
    open_all(EX);
    put(ROOTS[root].name);
    word("attached", (DWORD)make(root, &mipmap, &made));
    put("\r\n");
    for (face = 1; face < ALL_FACES; face++) {
        DWORD caps[4] = {TEXTURE, 0, 0, 0};
        void *object;
        void *next = NULL;
        HRESULT hr;
        ask(made, face, &object);
        hr = ((CALL3)SLOT(object, 12))(object, caps, &next);
        put("  ");
        put(FACES[face].name);
        word("get", (DWORD)hr);
        if (hr == 0) {
            word("version", version_of(next));
            word("refs", refs(next));
            word("release", release(next));
        }
        put("\r\n");
        line("    enum", (DWORD)((CALL3)SLOT(object, 9))(object, NULL, (void *)attached_seen));
        release(object);
    }
    word(" release", release(made));
    put("\r\n");
    word(" target", (DWORD)make(root, &plain, &target));
    word("z", (DWORD)make(root, &z, &depth));
    put("\r\n");
    for (face = 1; face < ALL_FACES; face++) {
        for (other = 1; other < ALL_FACES; other++) {
            DWORD caps[4] = {ZBUFFER, 0, 0, 0};
            void *object;
            void *extra;
            void *got = NULL;
            HRESULT hr;
            ask(target, face, &object);
            ask(depth, other, &extra);
            put("  ");
            put(FACES[face].name);
            put("+");
            put(FACES[other].name);
            word("add", (DWORD)((CALL2)SLOT(object, 3))(object, extra));
            word("target", refs(target));
            word("depth", refs(depth));
            word("extra", refs(extra));
            hr = ((CALL3)SLOT(object, 12))(object, caps, &got);
            word("get", (DWORD)hr);
            if (hr == 0) {
                word("version", version_of(got));
                word("release", release(got));
            }
            word("delete", (DWORD)((CALL3)SLOT(object, 8))(object, NULL, extra));
            word("extra", release(extra));
            word("object", release(object));
            put("\r\n");
        }
    }
    word(" depth", release(depth));
    word("target", release(target));
    close_all();
}

/* EnumSurfaces・GetGDISurface・GetSurfaceFromDC が返す面の版。 */
static void found(DWORD root) {
    static const struct shape plain = {"plain", 0x40 | SYSTEM, 0};
    static const struct shape primary = {"primary", 0x200, 0};
    void *made;
    void *screen;
    void *got = NULL;
    HANDLE dc = NULL;
    HANDLE device = NULL;
    DWORD other;
    HRESULT hr;
    open_all(EX);
    put(ROOTS[root].name);
    word("found", (DWORD)make(root, &plain, &made));
    word("primary", (DWORD)make(root, &primary, &screen));
    put("\r\n");
    for (other = 0; other < ROOT_COUNT; other++) {
        put("  by ");
        put(ROOTS[other].name);
        put("\r\n");
        line("    enum", (DWORD)((ENUM)SLOT(dd[other], 9))(dd[other], 0x11, NULL, NULL, (void *)attached_seen));
        got = NULL;
        hr = ((CALL2)SLOT(dd[other], 14))(dd[other], &got);
        put("    gdi");
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("version", version_of(got));
            word("release", release(got));
        }
        put("\r\n");
    }
    line("  getdc", (DWORD)((CALL2)SLOT(made, 17))(made, &dc));
    for (other = 0; other < 2; other++) {
        got = NULL;
        hr = ((CALL3)SLOT(dd[other], 24))(dd[other], dc, &got);
        put("  fromdc ");
        put(ROOTS[other].name);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("version", version_of(got));
            word("release", release(got));
        }
        put("\r\n");
    }
    got = (void *)0x5a5a5a5a;
    hr = GetSurfaceFromDC(dc, &got, &device);
    put("  export");
    word("hr", (DWORD)hr);
    if (hr == 0) {
        word("version", version_of(got));
        word("refs", refs(got));
        word("release", release(got));
        word("device", device != NULL);
        word("samedc", device == dc);
    }
    put("\r\n");
    got = (void *)0x5a5a5a5a;
    hr = GetSurfaceFromDC(dc, &got, NULL);
    put("  export.nodevice");
    word("hr", (DWORD)hr);
    if (hr == 0) {
        word("release", release(got));
    } else {
        word("out", (DWORD)got);
    }
    put("\r\n");
    device = (HANDLE)0x5a5a5a5a;
    line("  export.noout", (DWORD)GetSurfaceFromDC(dc, NULL, &device));
    line("    device", device == (HANDLE)0x5a5a5a5a);
    got = (void *)0x5a5a5a5a;
    line("  export.null", (DWORD)GetSurfaceFromDC(NULL, &got, &device));
    line("    out", (DWORD)got);
    line("    device", device == (HANDLE)0x5a5a5a5a ? 0x5a5a5a5a : device != NULL);
    line("  releasedc", (DWORD)((CALL2)SLOT(made, 26))(made, dc));
    got = (void *)0x5a5a5a5a;
    line("  export.closed", (DWORD)GetSurfaceFromDC(dc, &got, &device));
    line("    out", (DWORD)got);
    word(" screen", release(screen));
    word("made", release(made));
    close_all();
}

/* 面が生きている間に DirectDraw を手放す。版 2・1 の作った面は DirectDraw の参照を持たず一緒に消え、触ると落ちるので見ない。 */
static void order(DWORD root) {
    static const struct shape plain = {"plain", 0x40 | SYSTEM, 0};
    void *made;
    DWORD other;
    open_all(EX);
    put(ROOTS[root].name);
    word("order", (DWORD)make(root, &plain, &made));
    for (other = 0; other < ROOT_COUNT; other++) {
        if (other != root) {
            word(ROOTS[other].name, release(dd[other]));
        }
    }
    word("lost", (DWORD)((CALL1)SLOT(made, 24))(made));
    word(ROOTS[root].name, release(dd[root]));
    put("\r\n");
    if (root >= 2) {
        return;
    }
    line("  lost", (DWORD)((CALL1)SLOT(made, 24))(made));
    line("  refs", refs(made));
    line("  release", release(made));
}

/* DirectDrawCreate の作った版 1 から 7 を問い合わせ、面を持ったまま先に手放す。 */
static void first(void) {
    static const struct shape plain = {"plain", 0x40 | SYSTEM, 0};
    void *one = NULL;
    void *made;
    line("create1", (DWORD)DirectDrawCreate(NULL, &one, NULL));
    ((LEVEL)SLOT(one, 20))(one, NULL, 8);
    ((CALL3)SLOT(one, 0))(one, &ROOTS[0].iid, &dd[0]);
    line("  one", refs(one));
    line("  seven", refs(dd[0]));
    line("  one.release", release(one));
    line("  make", (DWORD)make(0, &plain, &made));
    line("  seven", refs(dd[0]));
    line("  seven.release", release(dd[0]));
    line("  lost", (DWORD)((CALL1)SLOT(made, 24))(made));
    line("  release", release(made));
}

void entry(void) {
    DWORD root;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddrefs: start\r\n");
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < sizeof SHAPES / sizeof SHAPES[0]; i++) {
            shape_row(root, &SHAPES[i]);
        }
        others(root);
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < 4; i++) {
            d3d_row(EX, root, i);
        }
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        attached(root);
        found(root);
    }
    first();
    for (root = 0; root < ROOT_COUNT; root++) {
        order(root);
    }
    put("ddrefs: exit\r\n");
    ExitProcess(42);
}

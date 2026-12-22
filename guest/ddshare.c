/*
 * DirectDrawCreate で作った DirectDraw の IDirect3D の版と、IDirect3D7 の装置・頂点バッファ・貼り付けた物が持つ参照。
 *
 * 四つの版の DirectDraw・IDirect3D7・描画先・装置・テクスチャ・深度の面・色表・クリッパ・頂点バッファの参照の数を、
 * 一つずつ作り、据え、手放すたびに書く。装置は RGB Emulation で、画面には出さない。
 */
#include "ddroots.h"

typedef HRESULT(WINAPI *MAKE_DEVICE)(void *self, const GUID *iid, void *target, void **out);
typedef HRESULT(WINAPI *MAKE_VERTICES)(void *self, DWORD *desc, void **out, DWORD flags);
typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const void *entries, void **out, void *outer);
typedef HRESULT(WINAPI *MAKE_CLIPPER)(void *self, DWORD flags, void **out, void *outer);
typedef HRESULT(WINAPI *SET_TEXTURE)(void *self, DWORD stage, void *texture);
typedef HRESULT(WINAPI *GET_TEXTURE)(void *self, DWORD stage, void **texture);
typedef HRESULT(WINAPI *SET_TARGET)(void *self, void *target, DWORD flags);
typedef HRESULT(WINAPI *DRAW_VERTICES)(void *self, DWORD kind, void *vertices, DWORD start, DWORD count, DWORD flags);

static const struct known DEVICES[] = {
    {"rgb", {0xa4665c60u, 0x2673, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}}},
    {"hal", {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}}},
    {"tnl", {0xf5049e78u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
    {"mmx", {0x881949a1u, 0xd6f3, 0x11d0, {0x89, 0xab, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"ref", {0x50936643u, 0x13e9, 0x11d1, {0x89, 0xaa, 0x00, 0xa0, 0xc9, 0x05, 0x41, 0x29}}},
    {"null", {0x8767df22u, 0xbacc, 0x11d1, {0x89, 0x69, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}}},
};

enum held { D3D, TARGET, OTHER, DEVICE, TEXTURE, DEPTH, PALETTE8, CLIP, VERTICES, HELD_COUNT };
static const char *const NAMES[] = {"d3d", "target", "other", "device", "texture", "depth", "palette", "clip", "vertices"};
static void *held[HELD_COUNT];

static void state(const char *name, DWORD hr) {
    DWORD i;
    put("  ");
    put(name);
    word("hr", hr);
    counts("dd");
    for (i = 0; i < HELD_COUNT; i++) {
        if (held[i] != NULL) {
            word(NAMES[i], refs(held[i]));
        }
    }
    put("\r\n");
}

/* 手放して、尽きたら覚えない。 */
static void let_go(enum held what) {
    DWORD left;
    if (held[what] == NULL) {
        return;
    }
    left = release(held[what]);
    put("  release ");
    put(NAMES[what]);
    word("left", left);
    held[what] = NULL;
    state("", left);
}

static DWORD make(DWORD root, enum held what, DWORD caps, DWORD bits) {
    clear(root < 2 ? 0x7c : 0x6c);
    desc[1] = 0x1007;
    desc[2] = 8;
    desc[3] = 8;
    desc[18] = 32;
    desc[21] = bits;
    if ((caps & 0x20000) != 0) {
        desc[19] = 0x400;
        desc[23] = 0xffff;
        if (root >= 2) {
            desc[1] = 0x47;
            desc[6] = 16;
        }
    } else if (bits == 8) {
        desc[19] = 0x60;
    } else {
        desc[19] = 0x40;
        desc[22] = 0xf800;
        desc[23] = 0x7e0;
        desc[24] = 0x1f;
    }
    desc[26] = caps;
    return (DWORD)((CALL4)SLOT(dd[root], 6))(dd[root], desc, &held[what], NULL);
}

static void device_holds(DWORD root, int device_first) {
    static DWORD entries[256];
    DWORD vertices[4] = {16, 0x800, 0x44, 3};
    void *seven;
    void *got = NULL;
    DWORD i;
    for (i = 0; i < HELD_COUNT; i++) {
        held[i] = NULL;
    }
    open_all(EX);
    put(ROOTS[root].name);
    put(device_first ? " device first\r\n" : " device last\r\n");
    state("d3d7", (DWORD)((CALL3)SLOT(dd[root], 0))(dd[root], &D3DS[3].iid, &held[D3D]));
    state("target", make(root, TARGET, 0x2840, 16));
    state("other", make(root, OTHER, 0x2840, 16));
    state("depth", make(root, DEPTH, 0x20800, 16));
    state("attach", (DWORD)((CALL2)SLOT(held[TARGET], 3))(held[TARGET], held[DEPTH]));
    ask(held[TARGET], 5, &seven);
    state("seven", 0);
    state("device", (DWORD)((MAKE_DEVICE)SLOT(held[D3D], 4))(held[D3D], &DEVICES[0].iid, seven, &held[DEVICE]));
    release(seven);
    state("seven.release", 0);
    if (held[DEVICE] != NULL) {
        state("getd3d", (DWORD)((CALL2)SLOT(held[DEVICE], 7))(held[DEVICE], &got));
        word("  same", got == held[D3D]);
        word("release", release(got));
        put("\r\n");
        state("gettarget", (DWORD)((CALL2)SLOT(held[DEVICE], 9))(held[DEVICE], &got));
        word("  release", release(got));
        put("\r\n");
    }
    state("texture", make(root, TEXTURE, 0x1800, 16));
    if (held[DEVICE] != NULL) {
        ask(held[TEXTURE], 5, &seven);
        state("settexture", (DWORD)((SET_TEXTURE)SLOT(held[DEVICE], 35))(held[DEVICE], 0, seven));
        release(seven);
        state("seven.release", 0);
        state("settexture.same", (DWORD)((SET_TEXTURE)SLOT(held[DEVICE], 35))(held[DEVICE], 0, seven));
        state("settexture.stage1", (DWORD)((SET_TEXTURE)SLOT(held[DEVICE], 35))(held[DEVICE], 1, seven));
        got = NULL;
        state("gettexture", (DWORD)((GET_TEXTURE)SLOT(held[DEVICE], 34))(held[DEVICE], 0, &got));
        word("  same", got == seven);
        if (got != NULL) {
            word("release", release(got));
        }
        put("\r\n");
        state("settexture.null", (DWORD)((SET_TEXTURE)SLOT(held[DEVICE], 35))(held[DEVICE], 1, NULL));
        ask(held[OTHER], 5, &seven);
        state("settarget", (DWORD)((SET_TARGET)SLOT(held[DEVICE], 8))(held[DEVICE], seven, 0));
        release(seven);
        state("seven.release", 0);
    }
    state("vertices", (DWORD)((MAKE_VERTICES)SLOT(held[D3D], 5))(held[D3D], vertices, &held[VERTICES], 0));
    state("palette", (DWORD)((MAKE_PALETTE)SLOT(dd[root], 5))(dd[root], 0x44, entries, &held[PALETTE8], NULL));
    state("clip", (DWORD)((MAKE_CLIPPER)SLOT(dd[root], 4))(dd[root], 0, &held[CLIP], NULL));
    state("setclip", (DWORD)((CALL2)SLOT(held[OTHER], 28))(held[OTHER], held[CLIP]));
    if (device_first) {
        let_go(DEVICE);
        let_go(VERTICES);
        let_go(D3D);
        let_go(TARGET);
        let_go(OTHER);
        let_go(TEXTURE);
        let_go(DEPTH);
        let_go(PALETTE8);
        let_go(CLIP);
    } else {
        let_go(D3D);
        let_go(CLIP);
        let_go(PALETTE8);
        let_go(DEPTH);
        let_go(TEXTURE);
        let_go(OTHER);
        let_go(TARGET);
        let_go(VERTICES);
        let_go(DEVICE);
    }
    close_all();
}

/* 装置の種類ごとの、作った装置が持つ参照の数。 */
static void device_kind(DWORD root, const struct known *kind, DWORD caps) {
    void *seven;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < HELD_COUNT; i++) {
        held[i] = NULL;
    }
    open_all(EX);
    put(ROOTS[root].name);
    put(" ");
    put(kind->name);
    word("caps", caps);
    ((CALL3)SLOT(dd[root], 0))(dd[root], &D3DS[3].iid, &held[D3D]);
    word("target", make(root, TARGET, caps, 16));
    ask(held[TARGET], 5, &seven);
    counts("before");
    held[DEVICE] = (void *)0x5a5a5a5a;
    hr = ((MAKE_DEVICE)SLOT(held[D3D], 4))(held[D3D], &kind->iid, seven, &held[DEVICE]);
    word("hr", (DWORD)hr);
    counts("made");
    word("seven", refs(seven));
    if (hr == 0) {
        word("release", release(held[DEVICE]));
        counts("after");
    } else {
        word("out", (DWORD)held[DEVICE]);
    }
    release(seven);
    word("target", release(held[TARGET]));
    word("d3d", release(held[D3D]));
    close_all();
}

/* 二つの版から IDirect3D7 を問い合わせ、参照がどちらの DirectDraw に付くか。 */
static void two_askers(DWORD first, DWORD second) {
    void *one = NULL;
    void *two = NULL;
    open_all(EX);
    put(ROOTS[first].name);
    put(" then ");
    put(ROOTS[second].name);
    word("first", (DWORD)((CALL3)SLOT(dd[first], 0))(dd[first], &D3DS[3].iid, &one));
    counts("dd");
    word("second", (DWORD)((CALL3)SLOT(dd[second], 0))(dd[second], &D3DS[3].iid, &two));
    word("same", one == two);
    counts("dd");
    word("release", release(two));
    counts("dd");
    word("release", release(one));
    counts("dd");
    /* 参照が尽きた後の問い合わせ。 */
    word("again", (DWORD)((CALL3)SLOT(dd[second], 0))(dd[second], &D3DS[3].iid, &two));
    word("same", one == two);
    counts("dd");
    word("release", release(two));
    counts("dd");
    close_all();
}

void entry(void) {
    DWORD root;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddshare: start\r\n");
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < ROOT_COUNT; i++) {
            two_askers(root, i);
        }
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        device_holds(root, 1);
        device_holds(root, 0);
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < sizeof DEVICES / sizeof DEVICES[0]; i++) {
            device_kind(root, &DEVICES[i], 0x2840);
            device_kind(root, &DEVICES[i], 0x6040);
        }
    }
    for (root = 0; root < ROOT_COUNT; root++) {
        for (i = 0; i < 4; i++) {
            d3d_row(OLD, root, i);
        }
    }
    put("ddshare: exit\r\n");
    ExitProcess(42);
}

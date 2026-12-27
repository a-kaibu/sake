/*
 * IDirectDrawGammaControl で画面の明るさの表を変えたときの答え。guest/ddgamma.c の行の後に表を変える。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *RAMP)(void *self, DWORD flags, WORD *ramp);

static WORD ramp[768] __attribute__((aligned(4)));
/* 表の番地を 4 の倍数からずらした時の答えも読む。 */
static WORD shifted[770] __attribute__((aligned(4)));
static WORD made_ramp[768] __attribute__((aligned(4)));
static WORD read_back[768] __attribute__((aligned(4)));

static void shape(void) {
    DWORD i;
    DWORD same = 1;
    DWORD identity = 1;
    for (i = 0; i < 768; i++) {
        if (read_back[i] != made_ramp[i]) {
            same = 0;
        }
        if (read_back[i] != (WORD)((i & 0xff) * 0x101)) {
            identity = 0;
        }
    }
    word("r0", read_back[0]);
    word("r1", read_back[1]);
    word("r128", read_back[128]);
    word("r255", read_back[255]);
    word("g128", read_back[384]);
    word("b128", read_back[640]);
    word("same", same);
    word("identity", identity);
}

static void get(const char *name, void *gamma) {
    DWORD i;
    for (i = 0; i < 768; i++) {
        read_back[i] = 0x5a5a;
    }
    put(name);
    word("get", (DWORD)((RAMP)SLOT(gamma, 3))(gamma, 0, read_back));
    shape();
    put("\r\n");
}

/* 番号 i の語を (i & 0xff) * scale + base にする。緑は半分、青は逆順。 */
static void set(const char *name, void *gamma, DWORD scale, DWORD base) {
    DWORD i;
    for (i = 0; i < 256; i++) {
        made_ramp[i] = (WORD)(i * scale + base);
        made_ramp[256 + i] = (WORD)(i * scale / 2 + base);
        made_ramp[512 + i] = (WORD)((255 - i) * scale + base);
    }
    put(name);
    line(" set", (DWORD)((RAMP)SLOT(gamma, 4))(gamma, 0, made_ramp));
    get(name, gamma);
}



static void row(DWORD root, const char *name, const struct wanted *wanted) {
    static const DWORD FLAGS[] = {0, 1, 2, 0x80000000u};
    void *made;
    void *gamma;
    void *again;
    void *back;
    DWORD face;
    DWORD i;
    HRESULT hr;
    put(ROOTS[root].name);
    put(" ");
    put(name);
    hr = make(root, wanted, &made);
    word("hr", (DWORD)hr);
    if (hr != 0) {
        put("\r\n");
        return;
    }
    word("refs", refs(made));
    word("ask", (DWORD)ask(made, 8, &gamma));
    word("refs", refs(gamma));
    word("made", refs(made));
    counts("dd");
    word("again", (DWORD)ask(made, 8, &again));
    word("same", again == gamma);
    word("refs", refs(gamma));
    word("release", release(again));
    put("\r\n");
    for (face = 0; face < FACE_COUNT; face++) {
        hr = ask(gamma, face, &back);
        put("  to ");
        put(FACES[face].name);
        word("hr", (DWORD)hr);
        if (hr == 0) {
            word("same", back == made);
            word("self", back == gamma);
            word("refs", refs(back));
            word("release", release(back));
        } else {
            word("out", (DWORD)back);
        }
        put("\r\n");
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        DWORD k;
        DWORD identity = 1;
        for (k = 0; k < 768; k++) {
            ramp[k] = 0x5a5a;
        }
        hr = ((RAMP)SLOT(gamma, 3))(gamma, FLAGS[i], ramp);
        put("  get");
        word("flags", FLAGS[i]);
        word("hr", (DWORD)hr);
        for (k = 0; k < 768; k++) {
            if (ramp[k] != (WORD)((k & 0xff) * 0x101)) {
                identity = 0;
            }
        }
        word("identity", identity);
        word("first", ramp[0]);
        word("last", ramp[767]);
        if (hr == 0) {
            word("set", (DWORD)((RAMP)SLOT(gamma, 4))(gamma, FLAGS[i], ramp));
        }
        put("\r\n");
    }
    set("half", gamma, 0x80, 0);
    set("black", gamma, 0, 0);
    set("raised", gamma, 0x40, 0x4000);
    set("steep", gamma, 0x200, 0);
    set("half.again", gamma, 0x80, 0);
    line("  get.shifted", (DWORD)((RAMP)SLOT(gamma, 3))(gamma, 0, shifted + 1));
    line("  set.shifted", (DWORD)((RAMP)SLOT(gamma, 4))(gamma, 0, shifted + 1));
    line("  get.null", (DWORD)((RAMP)SLOT(gamma, 3))(gamma, 0, NULL));
    line("  set.null", (DWORD)((RAMP)SLOT(gamma, 4))(gamma, 0, NULL));
    line("  gamma.release", release(gamma));
    line("  made.release", release(made));
}

void entry(void) {
    static const struct wanted SCREEN = {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    static const struct wanted HIDDEN = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | SYSTEM, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    static const struct wanted LOCAL = {HAS_CAPS | HAS_SIZE, 16, 8, 0, {PLAIN | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddramp: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        row(root, "primary", &SCREEN);
        row(root, "system", &HIDDEN);
        row(root, "video", &LOCAL);
    }
    end_all();
    put("ddramp: exit\r\n");
    ExitProcess(42);
}

/*
 * IDirectDrawGammaControl で画面の明るさの表を変えたときの答え。
 *
 * ddgamma と同じ開き方で、表を決めて読み直し、面の作り直しと協調レベルの後に表が残るかを読む。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *RAMP)(void *self, DWORD flags, WORD *ramp);

static WORD made_ramp[768];
static WORD read_back[768];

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

static void round_trip(const char *name, DWORD root) {
    static const struct wanted SCREEN = {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *made;
    void *gamma;
    line(name, (DWORD)make(root, &SCREEN, &made));
    line("gamma", (DWORD)ask(made, 8, &gamma));
    get("first", gamma);
    set("half", gamma, 0x80, 0);
    set("black", gamma, 0, 0);
    set("raised", gamma, 0x40, 0x4000);
    set("steep", gamma, 0x200, 0);
    set("half.again", gamma, 0x80, 0);
    release(gamma);
    release(made);
    line(name, (DWORD)make(root, &SCREEN, &made));
    line("gamma", (DWORD)ask(made, 8, &gamma));
    get("remade", gamma);
    release(gamma);
    release(made);
}

void entry(void) {
    DWORD root;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddfade: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        round_trip(ROOTS[root].name, root);
    }
    end_all();
    put("ddfade: exit\r\n");
    ExitProcess(42);
}

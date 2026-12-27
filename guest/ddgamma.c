/*
 * IDirectDrawGammaControl: 問い合わせの答えと番地、参照の数、GetGammaRamp・SetGammaRamp の引数の検査。
 *
 * 画面の色を変えないよう、SetGammaRamp へは GetGammaRamp の返した表だけを渡す。表を変える答えは guest/ddfade.c。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *RAMP)(void *self, DWORD flags, WORD *ramp);

static WORD ramp[768];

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
    put("ddgamma: start\r\n");
    open_all(EX);
    for (root = 0; root < ROOT_COUNT; root++) {
        row(root, "primary", &SCREEN);
        row(root, "system", &HIDDEN);
        row(root, "video", &LOCAL);
    }
    end_all();
    put("ddgamma: exit\r\n");
    ExitProcess(42);
}

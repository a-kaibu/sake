/*
 * GL の状態 (有効・行列の積み・属性の積み・誤りの値) と wgl の文脈へ、乱数の呼び出しの列を当てる (docs/sequence.md)。
 *
 * 一手ごとに、今の文脈の番号と、読める状態を書く。glBegin の中では状態を読まない。文脈の無いとき、GL の呼び出しは飛ばす。
 * 列は決まった種から作るので、どこで動かしても同じ。
 */
#define OUT_HELD 4096
#include "glbits.h"

enum { CONTEXTS = 3, STEPS = 200 };

typedef struct {
    DWORD act, a, b, c;
} OP;

#include "sequence.h"

static HDC dc;
static HGLRC contexts[CONTEXTS];
/* 一度でも今のものにしたか (していない文脈からの写しは測らない)。 */
static BOOL used[CONTEXTS];
static BOOL inside;

/* 有効にする物: 検査・混ぜ方・塗り方・光。 */
static const DWORD caps[] = {0x0B71, 0x0BE2, 0x0B44, 0x0C11, 0x0BD0, 0x0BC0, 0x0B90, 0x0B50, 0x0B57, 0x0B60, 0x4000, 0x4001, 0x0DE1, 0x0DE0, 0x0BA1, 0x0B20, 0x0B10, 0x0B24, 0x3000, 0x2A01};
enum { CAPS = sizeof caps / sizeof caps[0] };
/* 行列の種類と、有効にする物の外の値。 */
static const DWORD modes[] = {0x1700, 0x1701, 0x1702, 0x1801};
static const DWORD masks[] = {0x00000001, 0x00000004, 0x00000008, 0x00000040, 0x00000100, 0x00001000, 0x00002000, 0x00004000, 0x00040000, 0x000FFFFF, 0, 0xFFFFFFFF};
enum { MASKS = sizeof masks / sizeof masks[0] };

static void plan(OP *op) {
    op->act = roll(16);
    op->a = roll(1024);
    op->b = roll(1024);
    op->c = roll(1024);
}

/* 今の文脈の番号。無ければ CONTEXTS。 */
static DWORD current(void) {
    HGLRC held = wglGetCurrentContext();
    DWORD i;
    for (i = 0; i < CONTEXTS; i++) {
        if (held != NULL && contexts[i] == held) {
            return i;
        }
    }
    return CONTEXTS;
}

static void answer(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void wgl(const OP *op) {
    DWORD i = op->b % CONTEXTS;
    DWORD j = op->c % CONTEXTS;
    switch (op->a % 6) {
    case 0:
        if (contexts[i] == NULL) {
            contexts[i] = wglCreateContext(dc);
            used[i] = FALSE;
            answer("create", i);
        }
        break;
    case 1:
        if (contexts[i] != NULL) {
            answer("delete", i);
            answer(" ok", (DWORD)wglDeleteContext(contexts[i]));
            contexts[i] = NULL;
        }
        break;
    case 2:
        if (contexts[i] != NULL) {
            answer("current", i);
            answer(" ok", (DWORD)wglMakeCurrent(dc, contexts[i]));
            used[i] = TRUE;
        }
        break;
    case 3:
        answer("release", (DWORD)wglMakeCurrent(NULL, NULL));
        break;
    case 4:
        if (contexts[i] != NULL && contexts[j] != NULL && i != j) {
            answer("share", i * 16 + j);
            answer(" ok", (DWORD)wglShareLists(contexts[i], contexts[j]));
        }
        break;
    default:
        if (contexts[i] != NULL && contexts[j] != NULL && i != j && used[i] && current() != j) {
            answer("copy", i * 16 + j);
            answer(" ok", (DWORD)wglCopyContext(contexts[i], contexts[j], masks[op->a / 6 % MASKS]));
        }
        break;
    }
}

static void run(const OP *op) {
    DWORD cap = caps[op->a % CAPS];
    if (inside) {
        switch (op->act % 4) {
        case 0:
            glEnd();
            inside = FALSE;
            answer("end", 0);
            break;
        case 1:
            glEnable(cap);
            answer("enable", cap);
            break;
        case 2:
            glPushMatrix();
            answer("push", 0);
            break;
        default:
            glColor3ub((BYTE)op->a, (BYTE)op->b, (BYTE)op->c);
            answer("color", op->a);
            break;
        }
        return;
    }
    if (op->act == 0 || current() == CONTEXTS) {
        wgl(op);
        return;
    }
    switch (op->act) {
    case 1:
        glEnable(cap);
        answer("enable", cap);
        break;
    case 2:
        glDisable(cap);
        answer("disable", cap);
        break;
    case 3:
        glMatrixMode(modes[op->b % 4]);
        answer("mode", modes[op->b % 4]);
        break;
    case 4:
        glPushMatrix();
        answer("push", 0);
        break;
    case 5:
        glPopMatrix();
        answer("pop", 0);
        break;
    case 6:
        if (op->a % 4 == 0) {
            glLoadIdentity();
            answer("identity", 0);
        } else {
            glTranslatef((float)(op->b % 7), (float)(op->c % 7), 0.0f);
            answer("translate", op->b % 7 * 16 + op->c % 7);
        }
        break;
    case 7:
        glPushAttrib(masks[op->a % MASKS]);
        answer("pushattrib", masks[op->a % MASKS]);
        break;
    case 8:
        glPopAttrib();
        answer("popattrib", 0);
        break;
    case 9:
        glShadeModel(0x1D00 + op->a % 3);
        answer("shade", op->a % 3);
        break;
    case 10:
        glCullFace(op->a % 4 == 3 ? 0x1234 : 0x0404 + op->a % 3 * (op->a % 3 == 2 ? 2 : 1));
        glFrontFace(0x0900 + op->b % 3);
        answer("face", op->a % 4 * 16 + op->b % 3);
        break;
    case 11:
        glLineWidth((float)(op->a % 6) - 1.0f);
        glPointSize((float)(op->b % 6) - 1.0f);
        answer("width", op->a % 6 * 16 + op->b % 6);
        break;
    case 12:
        glDepthFunc(0x0200 + op->a % 10);
        glBlendFunc(op->b % 12 < 2 ? op->b % 12 : 0x0300 + op->b % 12 - 2, op->c % 12 < 2 ? op->c % 12 : 0x0300 + op->c % 12 - 2);
        answer("func", op->a % 10 * 256 + op->b % 12 * 16 + op->c % 12);
        break;
    case 13:
        glColor3ub((BYTE)op->a, (BYTE)op->b, (BYTE)op->c);
        answer("color", op->a);
        break;
    case 14:
        glBegin(op->a % 11);
        inside = op->a % 11 < 10;
        answer("begin", op->a % 11);
        break;
    default:
        glEnd();
        answer("end", 0);
        break;
    }
}

static void value(DWORD name) {
    int got[16] = {0};
    glGetIntegerv(name, got);
    put(" ");
    put_hex((DWORD)got[0]);
}

static void moved(DWORD name) {
    int got[16] = {0};
    glGetIntegerv(name, got);
    put(" ");
    put_hex((DWORD)got[12]);
    put(",");
    put_hex((DWORD)got[13]);
}

static void all(void) {
    DWORD now = current();
    DWORD on = 0;
    DWORD i;
    answer(" at", now);
    if (now == CONTEXTS || inside) {
        put("\r\n");
        return;
    }
    answer(" error", glGetError());
    for (i = 0; i < CAPS; i++) {
        on |= (DWORD)glIsEnabled(caps[i]) << i;
    }
    answer(" on", on);
    value(0x0BA0); /* 行列の種類 */
    value(0x0BA3); /* 行列の積みの深さ */
    value(0x0BA4);
    value(0x0BA5);
    value(0x0BB0); /* 属性の積みの深さ */
    value(0x0B54); /* 塗り方 */
    value(0x0B45); /* 捨てる面 */
    value(0x0B46);
    value(0x0B21); /* 線の太さ */
    value(0x0B11);
    value(0x0B74); /* 奥行きの比べ方 */
    value(0x0BE1);
    value(0x0BE0);
    value(0x0B00); /* 色 */
    moved(0x0BA6);
    moved(0x0BA7);
    moved(0x0BA8);
    put("\r\n");
}

static void fresh(void) {
    DWORD i;
    for (i = 0; i < CONTEXTS; i++) {
        contexts[i] = NULL;
        used[i] = FALSE;
    }
    inside = FALSE;
    contexts[0] = wglCreateContext(dc);
    used[0] = TRUE;
    wglMakeCurrent(dc, contexts[0]);
}

static void drop(void) {
    DWORD i;
    if (inside) {
        glEnd();
        inside = FALSE;
    }
    wglMakeCurrent(NULL, NULL);
    for (i = 0; i < CONTEXTS; i++) {
        if (contexts[i] != NULL) {
            wglDeleteContext(contexts[i]);
            contexts[i] = NULL;
        }
    }
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    begin("glrandom");
    dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    play(4);
    finish("glrandom");
}

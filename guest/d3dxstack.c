/*
 * ID3DXMatrixStack (d3dx9_35.dll の D3DXCreateMatrixStack): 返す値、参照の数、GetTop の番地の動き、各操作の行列。
 *
 * 行列の答えは CPU の近似の命令で変わるので、同じ DLL の D3DXMatrixMultiply などで作った行列とビットで比べて、合うかを書く。
 * x87 の精度 53 ビットと 24 ビットの両方で測る。番地 0 の引数の呼び出しは、例外が起きればその番号を書く。
 */
#include "out.h"
#include "guard.h"

int _fltused = 0;

typedef long HRESULT;
typedef unsigned short WORD;
typedef unsigned char BYTE;
typedef struct {
    float m[16];
} MATRIX;
typedef struct {
    float x, y, z;
} VECTOR;

IMPORT HRESULT WINAPI D3DXCreateMatrixStack(DWORD flags, void **stack);
IMPORT MATRIX *WINAPI D3DXMatrixMultiply(MATRIX *to, const MATRIX *left, const MATRIX *right);
IMPORT MATRIX *WINAPI D3DXMatrixRotationAxis(MATRIX *to, const VECTOR *axis, float angle);
IMPORT MATRIX *WINAPI D3DXMatrixRotationYawPitchRoll(MATRIX *to, float yaw, float pitch, float roll);
IMPORT MATRIX *WINAPI D3DXMatrixScaling(MATRIX *to, float x, float y, float z);
IMPORT MATRIX *WINAPI D3DXMatrixTranslation(MATRIX *to, float x, float y, float z);

typedef HRESULT(WINAPI *CALL0)(void *self);
typedef HRESULT(WINAPI *CALL1)(void *self, const void *a);
typedef HRESULT(WINAPI *TURN)(void *self, const VECTOR *axis, float angle);
typedef HRESULT(WINAPI *THREE)(void *self, float x, float y, float z);
typedef HRESULT(WINAPI *QUERY)(void *self, const void *iid, void **found);
typedef MATRIX *(WINAPI *TOP)(void *self);

enum {
    QUERY_INTERFACE,
    ADD_REF,
    RELEASE,
    POP,
    PUSH,
    LOAD_IDENTITY,
    LOAD_MATRIX,
    MULT_MATRIX,
    MULT_MATRIX_LOCAL,
    ROTATE_AXIS,
    ROTATE_AXIS_LOCAL,
    ROTATE_YPR,
    ROTATE_YPR_LOCAL,
    SCALE,
    SCALE_LOCAL,
    TRANSLATE,
    TRANSLATE_LOCAL,
    GET_TOP
};

#define SLOT(type, object, index) ((type)(*(void ***)(object))[index])

static void *stack;

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static MATRIX *top(void) {
    return SLOT(TOP, stack, GET_TOP)(stack);
}

static DWORD random_word(void) {
    static DWORD seed = 20261226;
    seed = seed * 1664525u + 1013904223u;
    return seed >> 8;
}

/* 小さい値を多く、たまに非数・無限大・非正規化数・-0 を混ぜる。 */
static float value(void) {
    static const DWORD ODD[] = {0x7FC00000, 0xFFC00001, 0x7F800001, 0x7F800000, 0xFF800000, 0x00000001, 0x80000000, 0x7F7FFFFF};
    union {
        DWORD word;
        float single;
    } made;
    DWORD pick = random_word() % 64;
    made.single = (float)(int)(random_word() % 4001) / 997.0f - 2.0f;
    if (pick < 8) {
        made.word = ODD[pick];
    }
    return made.single;
}

static void filled(MATRIX *to) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        to->m[i] = value();
    }
}

static DWORD same(const MATRIX *left, const MATRIX *right) {
    const DWORD *a = (const DWORD *)left->m;
    const DWORD *b = (const DWORD *)right->m;
    DWORD i;
    for (i = 0; i < 16; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static void matrix_line(const char *name, const MATRIX *matrix) {
    const DWORD *words = (const DWORD *)matrix->m;
    DWORD i;
    put(name);
    for (i = 0; i < 16; i++) {
        field(" ", words[i]);
    }
    put("\r\n");
}

/* 一つの操作: 元の行列を据えて操作し、同じ DLL の関数で作った行列を後ろに掛けた物と前に掛けた物に比べる。 */
static void compared(const char *name, DWORD method, DWORD rounds) {
    DWORD after = 0, before = 0, failed = 0, i;
    for (i = 0; i < rounds; i++) {
        MATRIX start, made, right, left;
        VECTOR axis;
        float x, y, z, angle;
        HRESULT hr;
        filled(&start);
        SLOT(CALL1, stack, LOAD_MATRIX)(stack, &start);
        axis.x = value();
        axis.y = value();
        axis.z = value();
        x = value();
        y = value();
        z = value();
        angle = value();
        if (method == MULT_MATRIX || method == MULT_MATRIX_LOCAL) {
            filled(&made);
            hr = SLOT(CALL1, stack, method)(stack, &made);
        } else if (method == ROTATE_AXIS || method == ROTATE_AXIS_LOCAL) {
            D3DXMatrixRotationAxis(&made, &axis, angle);
            hr = SLOT(TURN, stack, method)(stack, &axis, angle);
        } else {
            if (method == ROTATE_YPR || method == ROTATE_YPR_LOCAL) {
                D3DXMatrixRotationYawPitchRoll(&made, x, y, z);
            } else if (method == SCALE || method == SCALE_LOCAL) {
                D3DXMatrixScaling(&made, x, y, z);
            } else {
                D3DXMatrixTranslation(&made, x, y, z);
            }
            hr = SLOT(THREE, stack, method)(stack, x, y, z);
        }
        failed += hr != 0;
        D3DXMatrixMultiply(&right, &start, &made);
        D3DXMatrixMultiply(&left, &made, &start);
        after += same(top(), &right);
        before += same(top(), &left);
    }
    put(name);
    field(" failed=", failed);
    field(" after=", after);
    field(" before=", before);
    put("\r\n");
}

static void create_null(void) { line("create.null", (DWORD)D3DXCreateMatrixStack(0, NULL)); }
static void load_null(void) { line("load.null", (DWORD)SLOT(CALL1, stack, LOAD_MATRIX)(stack, NULL)); }
static void mult_null(void) { line("mult.null", (DWORD)SLOT(CALL1, stack, MULT_MATRIX)(stack, NULL)); }
static void local_null(void) { line("local.null", (DWORD)SLOT(CALL1, stack, MULT_MATRIX_LOCAL)(stack, NULL)); }
static void axis_null(void) { line("axis.null", (DWORD)SLOT(TURN, stack, ROTATE_AXIS)(stack, NULL, 1.0f)); }

static void tried(const char *name, void (*body)(void)) {
    if (escapes(body)) {
        put(name);
        line(".raised", raised);
    }
}

static const DWORD IID_STACK[4] = {0xC7885BA7u, 0x4FE7F990u, 0x15852D92u, 0x85DD77E4u};
static const DWORD IID_UNKNOWN_WORDS[4] = {0, 0, 0x000000C0u, 0x46000000u};
static const DWORD IID_OTHER[4] = {1, 2, 3, 4};

static void asked(const char *name, const DWORD *iid) {
    void *found = (void *)0xAAAAAAAAu;
    HRESULT hr = SLOT(QUERY, stack, QUERY_INTERFACE)(stack, iid, &found);
    put(name);
    field("=", (DWORD)hr);
    field(" found=", found == stack ? 1u : found == NULL ? 0u : found == (void *)0xAAAAAAAAu ? 3u : 2u);
    put("\r\n");
    if (hr == 0) {
        SLOT(CALL0, stack, RELEASE)(stack);
    }
}

/* GetTop の番地を、作った直後の番地からのバイトで書く。 */
static void placed(const char *name, const MATRIX *first) {
    put(name);
    field(" at=", (DWORD)((const BYTE *)top() - (const BYTE *)first));
    put("\r\n");
}

static void depth(void) {
    MATRIX *first = top();
    MATRIX one, two;
    DWORD i, stayed = 1, kept = 1;
    matrix_line("fresh", first);
    line("pop.empty", (DWORD)SLOT(CALL0, stack, POP)(stack));
    placed("pop.empty", first);
    filled(&one);
    SLOT(CALL1, stack, LOAD_MATRIX)(stack, &one);
    line("load.same", same(top(), &one));
    line("push", (DWORD)SLOT(CALL0, stack, PUSH)(stack));
    placed("push", first);
    line("push.copies", same(top(), &one));
    filled(&two);
    SLOT(CALL1, stack, LOAD_MATRIX)(stack, &two);
    line("below.kept", same(first, &one));
    line("pop", (DWORD)SLOT(CALL0, stack, POP)(stack));
    placed("pop", first);
    line("pop.restores", same(top(), &one));
    line("pop.again", (DWORD)SLOT(CALL0, stack, POP)(stack));
    placed("pop.again", first);
    line("pop.again.same", same(top(), &one));
    line("identity", (DWORD)SLOT(CALL0, stack, LOAD_IDENTITY)(stack));
    matrix_line("identity", top());
    line("align", (DWORD)top() & 15);
    SLOT(CALL1, stack, LOAD_MATRIX)(stack, &one);
    /* 深く積んで降ろす: 番地が 64 バイトずつ動かない段を全て書く。 */
    for (i = 0; i < 80; i++) {
        const BYTE *before = (const BYTE *)top();
        HRESULT hr = SLOT(CALL0, stack, PUSH)(stack);
        if (hr != 0 || (const BYTE *)top() - before != 64) {
            field("push.moved level=", i + 1);
            field(" hr=", (DWORD)hr);
            field(" copied=", same(top(), &one));
            put("\r\n");
        }
        stayed &= (DWORD)(hr == 0);
    }
    line("pushed", stayed);
    for (i = 0; i < 80; i++) {
        const BYTE *before = (const BYTE *)top();
        kept &= SLOT(CALL0, stack, POP)(stack) == 0;
        if (before - (const BYTE *)top() != 64) {
            field("pop.moved level=", 80 - i - 1);
            field(" copied=", same(top(), &one));
            put("\r\n");
        }
    }
    line("popped", kept);
    line("popped.restores", same(top(), &one));
}

static void precision(WORD control) {
    __asm__ __volatile__("fldcw %0" : : "m"(control));
    line("control", control);
    compared("mult", MULT_MATRIX, 64);
    compared("mult.local", MULT_MATRIX_LOCAL, 64);
    compared("axis", ROTATE_AXIS, 64);
    compared("axis.local", ROTATE_AXIS_LOCAL, 64);
    compared("ypr", ROTATE_YPR, 64);
    compared("ypr.local", ROTATE_YPR_LOCAL, 64);
    compared("scale", SCALE, 64);
    compared("scale.local", SCALE_LOCAL, 64);
    compared("translate", TRANSLATE, 64);
    compared("translate.local", TRANSLATE_LOCAL, 64);
}

void entry(void) {
    void *made = (void *)0xAAAAAAAAu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxstack: start\r\n");
    line("create.flags", (DWORD)D3DXCreateMatrixStack(5, &made));
    line("create.flags.made", made != (void *)0xAAAAAAAAu && made != NULL);
    SLOT(CALL0, made, RELEASE)(made);
    line("create", (DWORD)D3DXCreateMatrixStack(0, &stack));
    line("addref", (DWORD)SLOT(CALL0, stack, ADD_REF)(stack));
    line("release", (DWORD)SLOT(CALL0, stack, RELEASE)(stack));
    asked("query.stack", IID_STACK);
    asked("query.unknown", IID_UNKNOWN_WORDS);
    asked("query.other", IID_OTHER);
    depth();
    precision(0x027F);
    precision(0x007F);
    tried("create.null", create_null);
    tried("load.null", load_null);
    tried("mult.null", mult_null);
    tried("local.null", local_null);
    tried("axis.null", axis_null);
    line("last", (DWORD)SLOT(CALL0, stack, RELEASE)(stack));
    put("d3dxstack: end\r\n");
    ExitProcess(42);
}

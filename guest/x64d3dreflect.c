/*
 * x64 の D3DReflect と反映のオブジェクトの全ての方法。答えの構造体は 0xDD で埋めてから受け取り、4 バイトごとに出す。
 * 番地の欄は 8 バイトで、番地そのものは出さず、指す文字列を出す。詰め物の書かれ方も分かる。シェーダーは実機の翻訳の出力。
 */
#include "out.h"

IMPORT DWORD WINAPI D3DReflect(const void *data, unsigned long long size, const void *iid, void **out);

#include "d3dshaders.h"

static const DWORD ELEVEN[4] = {0x8D536CA1, 0x49560CCA, 0x697837A8, 0x84557563};
static const DWORD TWELVE[4] = {0x5A58797D, 0x478DA72C, 0xC6EFA28B, 0x8EE8EFB0};
static const DWORD UNKNOWN[4] = {0, 0, 0x000000C0, 0x46000000};

#define VT(object) (*(void ***)(object))
#define M0(object, slot) (((unsigned long long(WINAPI *)(void *))VT(object)[slot])(object))
#define M1(object, slot, a) (((unsigned long long(WINAPI *)(void *, unsigned long long))VT(object)[slot])(object, (unsigned long long)(a)))
#define M2(object, slot, a, b) (((unsigned long long(WINAPI *)(void *, unsigned long long, unsigned long long))VT(object)[slot])(object, (unsigned long long)(a), (unsigned long long)(b)))
#define M3(object, slot, a, b, c) (((unsigned long long(WINAPI *)(void *, unsigned long long, unsigned long long, unsigned long long))VT(object)[slot])(object, (unsigned long long)(a), (unsigned long long)(b), (unsigned long long)(c)))

static DWORD desc[48];

static void clear(void) {
    DWORD i;
    for (i = 0; i < 48; i++) {
        desc[i] = 0xddddddddu;
    }
}

static void value(DWORD number) {
    put(" ");
    put_hex(number);
}

static void string(const char *text) {
    if (text == NULL) {
        put(" null");
        return;
    }
    put(" \"");
    put(text);
    put("\"");
}

/* 署名の要素の欄の、二つの BYTE の後ろの詰め物と末尾の詰め物は、実機では不定のことがある。書かれていれば 0 にして出す。 */
static void settle(void) {
    if (desc[6] != 0xddddddddu) {
        desc[6] &= 0xffffu;
    }
    if (desc[9] != 0xddddddddu) {
        desc[9] = 0;
    }
}

/* 構造体 `count` 語を出す。`addresses` の立った語から 8 バイトは文字列の番地。`blob` の立った語からは番地の有無だけ。 */
static void show(const char *what, DWORD result, DWORD count, unsigned long long addresses, unsigned long long blobs) {
    DWORD i;
    put(what);
    value(result);
    put(":");
    for (i = 0; i < count; i++) {
        if ((addresses >> i & 1) && desc[i] != 0xddddddddu) {
            string(*(const char **)&desc[i]);
            i++;
        } else if ((blobs >> i & 1) && desc[i] != 0xddddddddu) {
            put(*(const void **)&desc[i] == NULL ? " null" : " data");
            if (*(const DWORD **)&desc[i] != NULL) {
                value(**(const DWORD **)&desc[i]);
            }
            i++;
        } else {
            value(desc[i]);
        }
    }
    put("\r\n");
}

static void kind(void *type, DWORD depth) {
    DWORD i, members;
    clear();
    show("  type", (DWORD)M1(type, 0, desc), 12, 1ull << 8, 0);
    members = desc[5];
    put("  names");
    for (i = 0; i <= members && members != 0xddddddddu; i++) {
        string((const char *)M1(type, 3, i));
    }
    put("\r\n");
    line("  interfaces", (DWORD)M0(type, 7));
    line("  sub.null", M0(type, 5) == 0);
    line("  base.null", M0(type, 6) == 0);
    line("  equal", (DWORD)M1(type, 4, type));
    line("  of", (DWORD)M1(type, 9, type));
    line("  implements", (DWORD)M1(type, 10, type));
    if (depth < 3) {
        for (i = 0; i < members && members != 0xddddddddu; i++) {
            void *member = (void *)M1(type, 1, i);
            line("  by.name", M1(type, 2, (const char *)M1(type, 3, i)) == (unsigned long long)member);
            kind(member, depth + 1);
        }
        for (i = 0; i < (DWORD)M0(type, 7); i++) {
            kind((void *)M1(type, 8, i), depth + 1);
        }
    }
}

static void shader(const char *title) {
    DWORD size = 0, i, k, result, buffers, variables, bound, inputs, outputs, patches;
    const unsigned char *code = code_of(title, &size);
    void *made, *other, *nobuffer, *novariable, *notype;
    unsigned long long slot = 0xddddddddddddddddull, flags;
    DWORD x = 0xddddddddu, y = 0xddddddddu, z = 0xddddddddu, level = 0xddddddddu;
    put("== ");
    put(title);
    put("\r\n");
    line("made", D3DReflect(code, size, ELEVEN, (void **)&slot));
    line("  high_untouched", (DWORD)(slot >> 32) == 0xddddddddu);
    made = (void *)slot;
    slot = 0xddddddddddddddddull;
    line("query.unknown", (DWORD)M2(made, 0, UNKNOWN, &slot));
    line("  same", slot == (unsigned long long)made);
    slot = 0xddddddddddddddddull;
    line("query.bad", (DWORD)M2(made, 0, &UNKNOWN[1], &slot));
    line("  null", slot == 0);
    line("addref", (DWORD)M0(made, 1));
    line("release", (DWORD)M0(made, 2));
    line("release", (DWORD)M0(made, 2));

    clear();
    show("shader", (DWORD)M1(made, 3, desc), 42, 1ull << 2, 0);
    buffers = desc[5];
    bound = desc[6];
    inputs = desc[7];
    outputs = desc[8];
    for (i = 0; i < buffers; i++) {
        void *buffer = (void *)M1(made, 4, i);
        const char *named;
        clear();
        show("buffer", (DWORD)M1(buffer, 0, desc), 8, 1, 0);
        named = *(const char **)desc;
        variables = desc[3];
        line("  by.name", M1(made, 5, named) == (unsigned long long)buffer);
        for (k = 0; k < variables; k++) {
            void *variable = (void *)M1(buffer, 1, k);
            void *type;
            clear();
            show(" variable", (DWORD)M1(variable, 0, desc), 13, 1, 1ull << 6);
            named = *(const char **)desc;
            line("  by.name", M1(buffer, 2, named) == (unsigned long long)variable);
            line("  by.shader", M1(made, 10, named) == (unsigned long long)variable);
            line("  buffer", M0(variable, 2) == (unsigned long long)buffer);
            line("  slot", (DWORD)M1(variable, 3, 0));
            type = (void *)M0(variable, 1);
            kind(type, 0);
        }
    }
    for (i = 0; i < bound; i++) {
        const char *named;
        clear();
        show("bound", (DWORD)M2(made, 6, i, desc), 12, 1, 0);
        named = *(const char **)desc;
        clear();
        show("bound.name", (DWORD)M2(made, 11, named, desc), 12, 1, 0);
    }
    for (i = 0; i <= inputs; i++) {
        clear();
        result = (DWORD)M2(made, 7, i, desc);
        settle();
        show("input", result, 12, 1, 0);
    }
    for (i = 0; i <= outputs; i++) {
        clear();
        result = (DWORD)M2(made, 8, i, desc);
        settle();
        show("output", result, 12, 1, 0);
    }
    clear();
    result = (DWORD)M2(made, 9, 0, desc);
    settle();
    show("patch", result, 12, 1, 0);
    put("counts");
    for (i = 12; i <= 17; i++) {
        value((DWORD)M0(made, i));
    }
    put("\r\n");
    if (buffers != 0) {
        line("interface.slots", (DWORD)M0(made, 18));
    }
    patches = (DWORD)M1(made, 19, &level);
    line("level", patches);
    line("  value", level);
    line("group", (DWORD)M3(made, 20, &x, &y, &z));
    value(x);
    value(y);
    value(z);
    put("\r\n");
    flags = M0(made, 21);
    line("flags.low", (DWORD)flags);
    line("flags.high", (DWORD)(flags >> 32));

    nobuffer = (void *)M1(made, 4, 99);
    novariable = (void *)M1(nobuffer, 1, 0);
    notype = (void *)M0(novariable, 1);
    clear();
    show("none.buffer", (DWORD)M1(nobuffer, 0, desc), 2, 0, 0);
    show("none.variable", (DWORD)M1(novariable, 0, desc), 2, 0, 0);
    show("none.type", (DWORD)M1(notype, 0, desc), 2, 0, 0);
    put("none.member");
    string((const char *)M1(notype, 3, 0));
    put("\r\n");
    line("none.sub", M0(notype, 5) == (unsigned long long)notype);

    slot = 0xddddddddddddddddull;
    line("twelve", D3DReflect(code, size, TWELVE, (void **)&slot));
    other = (void *)slot;
    if (bound != 0) {
        clear();
        show("bound.twelve", (DWORD)M2(other, 6, 0, desc), 14, 1, 0);
    }
    line("release", (DWORD)M0(other, 2));
    line("release", (DWORD)M0(made, 2));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64d3dreflect: start\r\n");
    shader("kin");
    shader("ps50");
    shader("vs40");
    shader("cs50");
    put("x64d3dreflect: end\r\n");
    ExitProcess(42);
}

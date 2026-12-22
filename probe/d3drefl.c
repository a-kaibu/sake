/*
 * D3DReflect の答えの縦断シナリオ (d3dcompiler_47.dll)。実機のコンパイラが作ったシェーダー (guest/d3dshaders.h) を渡し、
 * ID3D11ShaderReflection と、そこから取れる定数バッファ・変数・型の方法の答えを全て書く。
 */
#include "out.h"
#ifndef NO_SHADERS
#include "d3dshaders.h"
#endif

IMPORT DWORD WINAPI D3DReflect(const void *data, DWORD size, const void *iid, void **reflector);

/* IID_ID3D11ShaderReflection (d3dcompiler_47)。 */
static const DWORD REFLECTION[4] = {0x8D536CA1, 0x49560CCA, 0x697837A8, 0x84557563};
#define METHOD(object, slot) ((*(void ***)(object))[slot])
#define CALL0(object, slot) (((DWORD(WINAPI *)(void *))METHOD(object, slot))((void *)(object)))
#define CALL1(object, slot, a) (((DWORD(WINAPI *)(void *, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a)))
#define CALL2(object, slot, a, b) (((DWORD(WINAPI *)(void *, DWORD, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a), (DWORD)(b)))
#define CALL3(object, slot, a, b, c) (((DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a), (DWORD)(b), (DWORD)(c)))

static DWORD desc[64];

static void hex(DWORD value) {
    char digits[10];
    DWORD at = 9;
    digits[9] = 0;
    do {
        digits[--at] = "0123456789abcdef"[value & 15];
        value >>= 4;
    } while (value != 0);
    put(" ");
    put(digits + at);
}

/* 文字列 (NULL なら NULL と書く)。 */
static void name(DWORD text) {
    put(text == 0 ? " NULL" : " '");
    if (text != 0) {
        put((const char *)text);
        put("'");
    }
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        desc[i] = 0xCCCCCCCC;
    }
}

/* 答えと、書かれた語 (strings の桁の立つ語は文字列) を書く。 */
static void show(const char *what, DWORD result, DWORD words, DWORD strings) {
    DWORD i;
    put(what);
    hex(result);
    put(" :");
    for (i = 0; i < words; i++) {
        if (i < 32 && ((strings >> i) & 1) != 0 && desc[i] != 0xCCCCCCCC) {
            name(desc[i]);
        } else {
            hex(desc[i]);
        }
    }
    put(desc[words] == 0xCCCCCCCC ? "\r\n" : " MORE\r\n");
}

static void show_type(void *type, DWORD depth) {
    DWORD members, i, result;
    clear();
    result = CALL1(type, 0, desc);
    show("    type", result, 8, 0x80);
    if (result != 0) {
        return;
    }
    members = desc[5];
    put("     sub");
    hex(CALL0(type, 5) != 0);
    hex(CALL0(type, 6) != 0);
    hex(CALL0(type, 7));
    hex(CALL1(type, 8, 0) != 0);
    hex(CALL1(type, 4, type));
    hex(CALL1(type, 9, type));
    hex(CALL1(type, 10, type));
    name(CALL1(type, 3, members));
    put("\r\n");
    for (i = 0; i < members && depth < 4; i++) {
        DWORD label = CALL1(type, 3, i);
        void *member = (void *)CALL1(type, 1, i);
        put("     member");
        name(label);
        hex((void *)CALL1(type, 2, label) == member);
        put("\r\n");
        show_type(member, depth + 1);
    }
}

static void show_variable(void *variable, void *buffer) {
    DWORD i, bytes, start, result;
    clear();
    result = CALL1(variable, 0, desc);
    start = desc[4];
    bytes = desc[2];
    if (start != 0 && start != 0xCCCCCCCC) {
        desc[4] = 1; /* 初期値の番地は機械ごとに違うので、在るかだけを書く。 */
    }
    show("   variable", result, 9, 0x1);
    if (start != 0 && start != 0xCCCCCCCC) {
        put("    default");
        for (i = 0; i < bytes / 4; i++) {
            hex(((const DWORD *)start)[i]);
        }
        put("\r\n");
    }
    put("    of");
    hex((void *)CALL0(variable, 2) == buffer);
    hex(CALL1(variable, 3, 0));
    hex(CALL1(variable, 3, 1));
    hex(CALL1(variable, 3, 2));
    put("\r\n");
    show_type((void *)CALL0(variable, 1), 0);
}

static void show_parameters(void *reflection, const char *what, DWORD slot, DWORD count) {
    DWORD i;
    for (i = 0; i <= count; i++) {
        DWORD result;
        clear();
        result = CALL2(reflection, slot, i, desc);
        desc[5] &= 0xFFFF; /* Mask と ReadWriteMask の 2 バイトだけを書く (後ろの詰め物は決まらない)。 */
        show(what, result, 8, 0x1);
    }
}

static void reflect(const char *title, const unsigned char *code, DWORD size) {
    void *reflection = NULL, *same = NULL;
    DWORD result, buffers, resources, inputs, outputs, patches, i, k, flags[2], sizes[3];
    result = D3DReflect(code, size, REFLECTION, &reflection);
    put("== ");
    put(title);
    hex(result);
    hex(reflection != NULL);
    put("\r\n");
    if (result != 0) {
        return;
    }
    clear();
    show(" shader", CALL1(reflection, 3, desc), 38, 0x2);
    buffers = desc[3];
    resources = desc[4];
    inputs = desc[5];
    outputs = desc[6];
    patches = desc[29];
    for (i = 0; i <= buffers; i++) {
        void *buffer = (void *)CALL1(reflection, 4, i);
        DWORD variables;
        clear();
        result = CALL1(buffer, 0, desc);
        show("  buffer", result, 5, 0x1);
        if (result != 0) {
            continue;
        }
        variables = desc[2];
        put("   by name");
        hex((void *)CALL1(reflection, 5, desc[0]) == buffer);
        put("\r\n");
        for (k = 0; k < variables; k++) {
            show_variable((void *)CALL1(buffer, 1, k), buffer);
        }
    }
    for (i = 0; i <= resources; i++) {
        clear();
        show("  resource", CALL2(reflection, 6, i, desc), 8, 0x1);
    }
    show_parameters(reflection, "  input", 7, inputs);
    show_parameters(reflection, "  output", 8, outputs);
    show_parameters(reflection, "  patch", 9, patches);
    put(" counts");
    for (i = 12; i <= 18; i++) {
        hex(CALL0(reflection, i));
    }
    flags[0] = flags[1] = 0xCCCCCCCC;
    hex(CALL1(reflection, 19, flags));
    hex(flags[0]);
    sizes[0] = sizes[1] = sizes[2] = 0xCCCCCCCC;
    hex(CALL3(reflection, 20, &sizes[0], &sizes[1], &sizes[2]));
    hex(sizes[0]);
    hex(sizes[1]);
    hex(sizes[2]);
    flags[0] = flags[1] = 0;
    flags[0] = ((DWORD(WINAPI *)(void *))METHOD(reflection, 21))(reflection);
    hex(flags[0]);
    put("\r\n absent");
    result = CALL1(reflection, 5, "no such name");
    hex(CALL1((void *)result, 0, desc));
    hex(CALL1((void *)CALL1((void *)result, 1, 0), 0, desc));
    hex(CALL1((void *)CALL1(reflection, 10, "no such name"), 0, desc));
    hex(CALL2(reflection, 11, "no such name", desc));
    hex(CALL1(reflection, 3, NULL));
    put("\r\n refs");
    hex(CALL2(reflection, 0, REFLECTION, &same));
    hex(same == reflection);
    hex(CALL0(reflection, 1));
    hex(CALL0(reflection, 2));
    hex(CALL0(reflection, 2));
    hex(CALL0(reflection, 2));
    put("\r\n");
}

#ifndef SHADERS_ONLY
void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof SHADERS / sizeof SHADERS[0]; i++) {
        reflect(SHADERS[i].name, SHADERS[i].code, SHADERS[i].size);
    }
    ExitProcess(42);
}
#endif

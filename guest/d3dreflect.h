/* D3DReflect と、反映の全ての答えを書く関数。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_D3DREFLECT_H
#define SAKE_GUEST_D3DREFLECT_H

#include "out.h"

IMPORT DWORD WINAPI D3DReflect(const void *data, DWORD size, const void *iid, void **reflector);

/* IID_ID3D11ShaderReflection (d3dcompiler_47)。 */
static const DWORD REFLECTION[4] = {0x8D536CA1, 0x49560CCA, 0x697837A8, 0x84557563};
#define METHOD(object, slot) ((*(void ***)(object))[slot])
#define CALL0(object, slot) (((DWORD(WINAPI *)(void *))METHOD(object, slot))((void *)(object)))
#define CALL1(object, slot, a) (((DWORD(WINAPI *)(void *, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a)))
#define CALL2(object, slot, a, b) (((DWORD(WINAPI *)(void *, DWORD, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a), (DWORD)(b)))
#define CALL3(object, slot, a, b, c) (((DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD))METHOD(object, slot))((void *)(object), (DWORD)(a), (DWORD)(b), (DWORD)(c)))

static DWORD desc[64];

/* 書き出す文字をためる所。 */
static char held[4096];
static DWORD filled_to;

static void flush(void) {
    DWORD written = 0;
    WriteFile(out, held, filled_to, &written, NULL);
    filled_to = 0;
}

static void say(const char *text) {
    for (; *text != 0; text++) {
        if (filled_to == sizeof held) {
            flush();
        }
        held[filled_to++] = *text;
    }
}

static void hex(DWORD value) {
    char digits[10];
    DWORD at = 9;
    digits[9] = 0;
    do {
        digits[--at] = "0123456789abcdef"[value & 15];
        value >>= 4;
    } while (value != 0);
    say(" ");
    say(digits + at);
}

/* 文字列 (NULL なら NULL と書く)。 */
static void name(DWORD text) {
    say(text == 0 ? " NULL" : " '");
    if (text != 0) {
        say((const char *)text);
        say("'");
    }
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        desc[i] = 0xCCCCCCCC;
    }
}

/* 答えと、`words` 語の構造体の書かれた語 (`strings` の桁の立つ語は文字列) を書く。後ろまで書かれれば MORE を付ける。 */
static void show(const char *what, DWORD result, DWORD words, DWORD strings) {
    DWORD i;
    say(what);
    hex(result);
    say(" :");
    for (i = 0; i < words; i++) {
        if (i < 32 && ((strings >> i) & 1) != 0 && desc[i] != 0xCCCCCCCC) {
            name(desc[i]);
        } else {
            hex(desc[i]);
        }
    }
    say(desc[words] == 0xCCCCCCCC ? "\r\n" : " MORE\r\n");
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
    say("     sub");
    hex(CALL0(type, 5) != 0);
    hex(CALL0(type, 6) != 0);
    hex(CALL0(type, 7));
    hex(CALL1(type, 8, 0) != 0);
    hex(CALL1(type, 4, type));
    hex(CALL1(type, 9, type));
    hex(CALL1(type, 10, type));
    name(CALL1(type, 3, members));
    say("\r\n");
    for (i = 0; i < members && depth < 4; i++) {
        DWORD label = CALL1(type, 3, i);
        void *member = (void *)CALL1(type, 1, i);
        say("     member");
        name(label);
        hex((void *)CALL1(type, 2, label) == member);
        say("\r\n");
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
        say("    default");
        for (i = 0; i < bytes / 4; i++) {
            hex(((const DWORD *)start)[i]);
        }
        say("\r\n");
    }
    say("    of");
    hex((void *)CALL0(variable, 2) == buffer);
    hex(CALL1(variable, 3, 0));
    hex(CALL1(variable, 3, 1));
    hex(CALL1(variable, 3, 2));
    say("\r\n");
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

static void reflect(const char *title, const void *code, DWORD size) {
    void *reflection = NULL, *same = NULL;
    DWORD result, described, buffers, resources, inputs, outputs, patches, i, k, sizes[3];
    unsigned __int64 flags;
    DWORD level = 0xCCCCCCCC;
    result = D3DReflect(code, size, REFLECTION, &reflection);
    say("== ");
    say(title);
    hex(result);
    hex(reflection != NULL);
    say("\r\n");
    if (result != 0) {
        return;
    }
    clear();
    show(" shader", CALL1(reflection, 3, desc), 38, 0x2);
    described = desc[1] != 0;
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
        say("   by name");
        hex((void *)CALL1(reflection, 5, desc[0]) == buffer);
        say("\r\n");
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
    say(" counts");
    for (i = 12; i <= 17; i++) {
        hex(CALL0(reflection, i));
    }
    /* 反映の情報が無ければ、インターフェイスの数は書いていないメモリの値になる。 */
    if (described) {
        hex(CALL0(reflection, 18));
    } else {
        say(" -");
    }
    hex(CALL1(reflection, 19, &level));
    hex(level);
    sizes[0] = sizes[1] = sizes[2] = 0xCCCCCCCC;
    hex(CALL3(reflection, 20, &sizes[0], &sizes[1], &sizes[2]));
    hex(sizes[0]);
    hex(sizes[1]);
    hex(sizes[2]);
    flags = ((unsigned __int64(WINAPI *)(void *))METHOD(reflection, 21))(reflection);
    hex((DWORD)flags);
    hex((DWORD)(flags >> 32));
    say("\r\n absent");
    result = CALL1(reflection, 5, "no such name");
    hex(CALL1((void *)result, 0, desc));
    hex(CALL1((void *)CALL1((void *)result, 1, 0), 0, desc));
    hex(CALL1((void *)CALL1(reflection, 10, "no such name"), 0, desc));
    hex(CALL2(reflection, 11, "no such name", desc));
    hex(CALL1(reflection, 3, NULL));
    say("\r\n refs");
    hex(CALL2(reflection, 0, REFLECTION, &same));
    hex(same == reflection);
    hex(CALL0(reflection, 1));
    hex(CALL0(reflection, 2));
    hex(CALL0(reflection, 2));
    hex(CALL0(reflection, 2));
    say("\r\n");
}

/* 文字の並びが同じか。 */
static int same_text(const char *one, const char *other) {
    while (*one != 0 && *one == *other) {
        one++;
        other++;
    }
    return *one == *other;
}

#endif

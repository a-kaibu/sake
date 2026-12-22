/* D3DReflect の断り方と、欠けた・壊れた入れ物の答え。 */
#define SHADERS_ONLY
#include "d3drefl.c"
IMPORT DWORD WINAPI D3DStripShader(const void *data, DWORD size, DWORD flags, void **blob);
IMPORT DWORD WINAPI D3DGetInputSignatureBlob(const void *data, DWORD size, void **blob);
typedef struct { const char *name; DWORD id[4]; } Named;
static const Named IDS[] = {
    {"IUnknown", {0x00000000, 0x00000000, 0x000000C0, 0x46000000}},
    {"11 of 43", {0x0A233719, 0x45783960, 0x3B207C9D, 0xC19C1D8B}},
    {"11 of 42", {0x17F27486, 0x4D8CA342, 0x5C7B0F84, 0x8A9A2A8E}},
    {"11 of 47", {0x8D536CA1, 0x49560CCA, 0x697837A8, 0x84557563}},
    {"12", {0x5A58797D, 0x478DA72C, 0xC6EFA28B, 0x8EE8EFB0}},
    {"10", {0xD40E20B6, 0x42ADF8F7, 0x8E9B2EAA, 0x4F6EF42F}},
    {"101", {0xC3457783, 0x47C2A846, 0x18AB0BB9, 0x8E3F1AE7}},
    {"zero", {0, 0, 0, 0}},
};
static unsigned char copy[8192];
static const unsigned char *code_of(const char *wanted, DWORD *size) {
    DWORD i, k;
    for (i = 0; i < sizeof SHADERS / sizeof SHADERS[0]; i++) {
        for (k = 0; wanted[k] != 0 && wanted[k] == SHADERS[i].name[k]; k++) {
        }
        if (wanted[k] == SHADERS[i].name[k]) {
            *size = SHADERS[i].size;
            return SHADERS[i].code;
        }
    }
    return NULL;
}
static void ask(const char *title, const void *data, DWORD size, const void *iid, int no_out) {
    void *made = (void *)0xAAAAAAAA;
    DWORD result;
    SetLastError(1234);
    result = D3DReflect(data, size, iid, no_out ? NULL : &made);
    put(title);
    hex(result);
    hex(GetLastError());
    put(made == NULL ? " null" : made == (void *)0xAAAAAAAA ? " kept" : " made");
    if (made != NULL && made != (void *)0xAAAAAAAA) {
        hex(CALL0(made, 2));
    }
    put("\r\n");
}
static void blob(const char *title, void *made) {
    const unsigned char *data = (const unsigned char *)CALL0(made, 3);
    DWORD size = CALL0(made, 4);
    put("## "); put(title); put("\r\n");
    reflect(title, data, size);
    CALL0(made, 2);
}
void entry(void) {
    const unsigned char *code;
    DWORD size, i, other;
    void *made = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    code = code_of("ps51", &size);
    for (i = 0; i < sizeof IDS / sizeof IDS[0]; i++) {
        ask(IDS[i].name, code, size, IDS[i].id, 0);
    }
    /* Direct3D 12 の同じ入れ物の、空間と番号の付く割り当て。 */
    if (D3DReflect(code, size, IDS[4].id, &made) == 0) {
        for (i = 0; i < 6; i++) {
            clear();
            show(" bind12", CALL2(made, 6, i, desc), 10, 0x1);
        }
        clear();
        show(" desc12", CALL1(made, 3, desc), 38, 0x2);
        for (i = 0; i < sizeof IDS / sizeof IDS[0]; i++) {
            void *same = (void *)0xAAAAAAAA;
            put(" query "); put(IDS[i].name);
            hex(CALL2(made, 0, IDS[i].id, &same));
            put(same == made ? " same" : same == NULL ? " null" : same == (void *)0xAAAAAAAA ? " kept" : " other");
            put("\r\n");
        }
        CALL0(made, 2);
    }
    ask("null out", code, size, REFLECTION, 1);
    ask("null out bad iid", code, size, IDS[7].id, 1);
    ask("null data", NULL, size, REFLECTION, 0);
    ask("null data bad iid", NULL, size, IDS[7].id, 0);
    ask("size 0", code, 0, REFLECTION, 0);
    ask("size 0 bad iid", code, 0, IDS[7].id, 0);
    ask("size less", code, size - 1, REFLECTION, 0);
    ask("size more", code, size + 1, REFLECTION, 0);
    for (i = 0; i < size; i++) copy[i] = code[i];
    copy[size - 1] ^= 1;
    ask("flipped", copy, size, REFLECTION, 0);
    ask("flipped bad iid", copy, size, IDS[7].id, 0);
    copy[0] = 'X';
    ask("not dxbc", copy, size, REFLECTION, 0);
    code = code_of("ps20", &size);
    ask("ps20", code, size, REFLECTION, 0);
    code = code_of("lib50", &size);
    ask("lib50", code, size, REFLECTION, 0);
    for (i = 0; i < 4; i++) {
        static const char *const NAMES[] = {"vs40", "gs50", "cs50", "vs91"};
        code = code_of(NAMES[i], &other);
        if (code != NULL && D3DStripShader(code, other, 1, &made) == 0) blob("no RDEF and STAT", made);
    }
    code = code_of("vs40", &other);
    if (D3DGetInputSignatureBlob(code, other, &made) == 0) blob("only ISGN", made);
    ExitProcess(42);
}

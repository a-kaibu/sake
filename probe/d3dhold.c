/* D3DReflect の型どうしの比較・無い名前で返る物の方法・NULL の引数 (d3dcompiler_47.dll)。 */
#define SHADERS_ONLY
#include "d3drefl.c"
static const DWORD OF12[4] = {0x5A58797D, 0x478DA72C, 0xC6EFA28B, 0x8EE8EFB0};
static void *types[200];
static DWORD count;
static DWORD find(DWORD type) {
    DWORD i;
    for (i = 0; i < count && types[i] != (void *)type; i++) {
    }
    return i == count ? 0xFFFFFFFF : i;
}
static void gather(DWORD type) {
    DWORD i, members;
    put(" t");
    hex(find(type) == 0xFFFFFFFF ? count : find(type));
    if (find(type) != 0xFFFFFFFF || count == 200) {
        return;
    }
    types[count++] = (void *)type;
    clear();
    CALL1(type, 0, desc);
    members = desc[5];
    name(desc[7]);
    put("(");
    for (i = 0; i < members; i++) {
        gather(CALL1(type, 1, i));
    }
    put(")");
    if (CALL0(type, 5) != 0) { put(" sub"); gather(CALL0(type, 5)); }
    if (CALL0(type, 6) != 0) { put(" base"); gather(CALL0(type, 6)); }
    members = CALL0(type, 7);
    for (i = 0; i < members; i++) { put(" face"); gather(CALL1(type, 8, i)); }
}
static void answer(DWORD result) {
    if (result < 2) {
        put(result != 0 ? "1" : "0");
    } else {
        hex(result);
    }
}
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
static void is(const char *what, DWORD value) { put(what); hex(value); put("\r\n"); }

static void is2(const char *what, DWORD value) { put(what); hex(value); put("\r\n"); }
static unsigned char copied[2][16384];
static DWORD first_type(DWORD made, DWORD buffer) { return CALL0(CALL1(CALL1(made, 4, buffer), 1, 0), 1); }
void entry(void) {
    static const char *const NAMES[] = {"kin", "ps50", "vs40", "ps40", "cs50", "ps51", "vs91", "debug", "ps93"};
    DWORD size[9], made[9][3], i, k, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 9; i++) {
        const unsigned char *code = code_of(NAMES[i], &size[i]);
        for (k = 0; k < size[i]; k++) copied[0][k] = copied[1][k] = code[k];
        for (k = 0; k < 3; k++) D3DReflect(k == 0 ? code : copied[k - 1], size[i], REFLECTION, (void **)&made[i][k]);
        clear(); CALL1(made[i][1], 3, desc);
        put(NAMES[i]); put(" creator in data"); hex(desc[1] - (DWORD)copied < sizeof copied);
        clear(); CALL1(CALL1(made[i][1], 4, 0), 0, desc); put(" name in data"); hex(desc[0] - (DWORD)copied < sizeof copied);
        put(" across copies"); hex(CALL1(first_type(made[i][0], 0), 4, first_type(made[i][1], 0))); hex(CALL1(first_type(made[i][1], 0), 4, first_type(made[i][2], 0)));
        for (k = 0; k < size[i]; k++) copied[0][k] = 0xDD;
        clear(); CALL1(CALL1(made[i][1], 4, 0), 0, desc); name(desc[0]); put("\r\n");
    }
    /* 別のシェーダーの型どうし: 記録の位置が同じ組と違う組。 */
    for (i = 0; i < 9; i++) {
        count = 0;
        for (j = 0; j < 9; j++) {
            DWORD buffers, variables, b, v;
            clear(); CALL1(made[j][0], 3, desc); buffers = desc[3];
            for (b = 0; b < buffers; b++) {
                clear(); CALL1(CALL1(made[j][0], 4, b), 0, desc); variables = desc[2];
                for (v = 0; v < variables; v++) {
                    DWORD type = CALL0(CALL1(CALL1(made[j][0], 4, b), 1, v), 1), mb, mv, mbs, mvs;
                    if (i == j) continue;
                    clear(); CALL1(made[i][0], 3, desc); mbs = desc[3];
                    for (mb = 0; mb < mbs; mb++) {
                        clear(); CALL1(CALL1(made[i][0], 4, mb), 0, desc); mvs = desc[2];
                        for (mv = 0; mv < mvs; mv++) {
                            DWORD mine = CALL0(CALL1(CALL1(made[i][0], 4, mb), 1, mv), 1), same = CALL1(mine, 4, type);
                            if (same != 1) { put(NAMES[i]); hex(mb); hex(mv); put(" "); put(NAMES[j]); hex(b); hex(v); put(" ->"); hex(same); hex(CALL1(mine, 9, type)); put("\r\n"); }
                        }
                    }
                }
            }
        }
    }
    ExitProcess(42);
}

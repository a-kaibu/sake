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
/* 無い物 (`buffer`・`variable`・`type`) の全ての方法。 */
static void nothing(const char *title, DWORD buffer, DWORD variable, DWORD type) {
    put(title);
    put(" buffer"); clear(); hex(CALL1(buffer, 0, desc)); hex(desc[0]); hex(CALL1(buffer, 1, 0) == variable); hex(CALL1(buffer, 2, "x") == variable);
    put(" variable"); clear(); hex(CALL1(variable, 0, desc)); hex(desc[0]); hex(CALL0(variable, 1) == type); hex(CALL0(variable, 2) == buffer); hex(CALL1(variable, 3, 0));
    put(" type"); clear(); hex(CALL1(type, 0, desc)); hex(desc[0]); hex(CALL1(type, 1, 0) == type); hex(CALL1(type, 2, "x") == type); name(CALL1(type, 3, 0));
    hex(CALL1(type, 4, type)); hex(CALL1(type, 4, types[0])); hex(CALL0(type, 5) == type); hex(CALL0(type, 6) == type); hex(CALL0(type, 7)); hex(CALL1(type, 8, 0) == type);
    hex(CALL1(type, 9, type)); hex(CALL1(type, 9, types[0])); hex(CALL1(type, 10, type)); hex(CALL1(type, 10, types[0]));
    put("\r\n");
}
static void bind(const char *title, void *made, const char *label) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        clear();
        show(title, CALL2(made, 6, i, desc), 10, 1);
    }
    clear();
    show(title, CALL2(made, 11, label, desc), 10, 1);
}
static void kinds(const char *title) {
    DWORD size, i, k, buffers, variables, made = 0, twice = 0, nobuffer, novariable, notype;
    const unsigned char *code = code_of(title, &size);
    count = 0;
    put("== "); put(title);
    hex(D3DReflect(code, size, REFLECTION, (void **)&made));
    hex(D3DReflect(code, size, REFLECTION, (void **)&twice));
    put("\r\n");
    clear();
    CALL1(made, 3, desc);
    buffers = desc[3];
    for (i = 0; i < buffers; i++) {
        DWORD buffer = CALL1(made, 4, i);
        clear();
        CALL1(buffer, 0, desc);
        variables = desc[2];
        name(desc[0]);
        put("\r\n");
        for (k = 0; k < variables; k++) {
            DWORD variable = CALL1(buffer, 1, k);
            clear();
            CALL1(variable, 0, desc);
            name(desc[0]);
            put(" named"); hex(CALL1(buffer, 2, desc[0]) == variable); hex(CALL1(made, 10, desc[0]) == variable);
            put(" same"); hex(CALL0(variable, 1) == CALL0(variable, 1));
            put(" slots"); hex(CALL1(variable, 3, 0)); hex(CALL1(variable, 3, 1)); hex(CALL1(variable, 3, 2)); hex(CALL1(variable, 3, 3)); hex(CALL1(variable, 3, -1));
            gather(CALL0(variable, 1));
            put("\r\n");
        }
    }
    nobuffer = CALL1(made, 4, 99);
    novariable = CALL1(nobuffer, 1, 0);
    notype = CALL0(novariable, 1);
    for (i = 0; i < count; i++) {
        DWORD t = (DWORD)types[i];
        DWORD many = CALL0(t, 7);
        hex(i);
        put(" sub"); hex(CALL0(t, 5) == 0 ? 0xF0F0 : find(CALL0(t, 5)));
        put(" base"); hex(CALL0(t, 6) == 0 ? 0xF0F0 : find(CALL0(t, 6)));
        put(" faces"); hex(many);
        for (k = 0; k <= many; k++) {
            DWORD face = CALL1(t, 8, k);
            hex(face == 0 ? 0xF0F0 : face == notype ? 0xEEEE : find(face));
        }
        put(" past"); hex(CALL1(t, 1, 99) == notype); hex(CALL1(t, 2, "none") == notype); name(CALL1(t, 3, 99));
        put(" none"); hex(CALL1(t, 4, notype)); hex(CALL1(t, 9, notype)); hex(CALL1(t, 10, notype));
        put("\r\n   equal "); for (k = 0; k < count; k++) answer(CALL1(t, 4, types[k]));
        put("\r\n   is    "); for (k = 0; k < count; k++) answer(CALL1(t, 9, types[k]));
        put("\r\n   does  "); for (k = 0; k < count; k++) answer(CALL1(t, 10, types[k]));
        put("\r\n");
    }
    nothing(" none by index", nobuffer, novariable, notype);
    nothing(" none by name", CALL1(made, 5, "none"), CALL1(made, 10, "none"), CALL1(types[0], 2, "none"));
    is(" same dummies", nobuffer == CALL1(made, 5, "none")); is(" ", novariable == CALL1(made, 10, "none")); is(" ", novariable == CALL1(CALL1(made, 4, 0), 1, 99)); is(" ", novariable == CALL1(CALL1(made, 4, 0), 2, "none"));
    is(" other object", nobuffer == CALL1(twice, 4, 99));
    is(" other type", CALL1(types[0], 4, CALL0(CALL1(CALL1(twice, 4, 0), 1, 0), 1)));
    CALL0(twice, 2);
    CALL0(made, 2);
}
void entry(void) {
    static const char *const LABELS[] = {"Things", "tex", "smp", "TEX", "tex[0]", "tex[1]", "tex[2]", "box", "box.size", "BOX", "Smp", "leaf.l", "leaf", "mids", "mids[1]", "", "rows", "Table", "many", "many[1]", "diffuse", "$Globals", "last"};
    DWORD size, i, k, made, other;
    const unsigned char *code;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    kinds("kin");
    kinds("ps50");
    kinds("vs40");
    for (k = 0; k < 4; k++) {
        static const char *const WHICH[] = {"kin", "ps50", "ps40", "ps51"};
        code = code_of(WHICH[k], &size);
        put("== names "); put(WHICH[k]); put("\r\n");
        D3DReflect(code, size, REFLECTION, (void **)&made);
        for (i = 0; i < sizeof LABELS / sizeof LABELS[0]; i++) {
            DWORD found;
            name((DWORD)LABELS[i]);
            clear(); hex(CALL1(CALL1(made, 5, LABELS[i]), 0, desc)); if (desc[0] != 0xCCCCCCCC) name(desc[0]);
            clear(); found = CALL1(made, 10, LABELS[i]); hex(CALL1(found, 0, desc)); if (desc[0] != 0xCCCCCCCC) { name(desc[0]); hex(desc[1]); }
            clear(); show(" bound", CALL2(made, 11, LABELS[i], desc), 8, 1);
        }
        CALL0(made, 2);
    }
    for (k = 0; k < 3; k++) {
        static const char *const WHICH[] = {"ps50", "ps40", "ps51"};
        static const char *const LABEL[] = {"tex", "diffuse", "t"};
        code = code_of(WHICH[k], &size);
        put("== twelve "); put(WHICH[k]); put("\r\n");
        D3DReflect(code, size, OF12, (void **)&made);
        bind(" made as 12", (void *)made, LABEL[k]);
        CALL2(made, 0, REFLECTION, &other);
        bind(" asked as 11", (void *)other, LABEL[k]);
        CALL0(made, 2); CALL0(made, 2);
        D3DReflect(code, size, REFLECTION, (void **)&made);
        CALL2(made, 0, OF12, &other);
        bind(" made as 11 asked as 12", (void *)other, LABEL[k]);
        CALL0(made, 2); CALL0(made, 2);
    }
    code = code_of("kin", &size);
    D3DReflect(code, size, REFLECTION, (void **)&made);
    SetLastError(77);
    is("null desc shader", CALL1(made, 3, 0));
    is("null desc buffer", CALL1(CALL1(made, 4, 0), 0, 0));
    is("null desc variable", CALL1(CALL1(CALL1(made, 4, 0), 1, 0), 0, 0));
    is("null desc type", CALL1(CALL0(CALL1(CALL1(made, 4, 0), 1, 0), 1), 0, 0));
    is("null desc bind", CALL2(made, 6, 0, 0));
    is("null desc bind past", CALL2(made, 6, 99, 0));
    is("null desc bind name", CALL2(made, 11, "tex", 0));
    is("null desc input", CALL2(made, 7, 0, 0));
    is("null desc output", CALL2(made, 8, 0, 0));
    is("null desc patch", CALL2(made, 9, 0, 0));
    is("null level", CALL1(made, 19, 0));
    is("null size", CALL3(made, 20, 0, 0, 0));
    code = code_of("cs50", &size);
    D3DReflect(code, size, REFLECTION, (void **)&other);
    is("null cs size", CALL3(other, 20, 0, 0, 0));
    clear();
    is("null cs one", CALL3(other, 20, 0, &desc[1], 0)); hex(desc[1]);
    is(" null desc none", CALL1(CALL1(made, 4, 99), 0, 0));
    is("last error", GetLastError());
    is("null name bind", CALL2(made, 11, 0, desc));
    is("null name buffer", CALL1(made, 5, 0) == CALL1(made, 4, 99));
    is("null name variable", CALL1(made, 10, 0) == CALL1(CALL1(made, 4, 99), 1, 0));
    is("null name in buffer", CALL1(CALL1(made, 4, 0), 2, 0) == CALL1(CALL1(made, 4, 99), 1, 0));
    is("null name member", CALL1(CALL0(CALL1(CALL1(made, 4, 0), 1, 0), 1), 2, 0));
    is("null query", CALL2(made, 0, REFLECTION, 0));
    ExitProcess(42);
}

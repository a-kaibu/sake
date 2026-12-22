/* D3DCompile・D3DCompile2・D3DCompileFromFile の引数の扱い: 答え・最後のエラー・取り込み・出力先に書いた物を書く。 */
#include "d3dinc.h"
#include "sehseen.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);
IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompile2(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, DWORD more, const void *data, DWORD bytes, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompileFromFile(const WCHAR *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);

/* 測定のファイルを置くディレクトリ。 */
#define PLACE "C:\\sake-d3dcompargs"
/* 画素の入口の関数。 */
#define PIXEL "float4 main(float4 c : COLOR) : SV_Target { return c; }\n"

/* é の付いた名前。 */
static const WCHAR ACCENT[] = {0xE9, '.', 'h', 0};
/* é の付いた名前で、前処理が誤りを見つけるファイル。 */
static const WCHAR ACCENT_EARLY[] = {0xE9, '.', 'f', 0};

/* 一つの呼び出しの引数。`outs` の 1 は容器、2 は誤りの文の出力先を渡す。 */
typedef struct {
    const char *what;
    const char *source;
    const char *name;
    const void *defines;
    const void *include;
    const char *start;
    const char *target;
    DWORD flags;
    DWORD effect;
    DWORD outs;
} Row;

static const char *const NONE[] = {NULL, NULL};
static const char *const VALUE[] = {"V", "0.5", "W", NULL, NULL, NULL};
static const char *const WRONG[] = {"9", "0.5", NULL, NULL};
static const char *const NAMED_FILE[] = {"V", "\"def.h\"", NULL, NULL};
static const char *const ODD[] = {"a b", "1", "c", "(", "+", "", "d(x)", "x", NULL, NULL};
static const char *const BLANK[] = {"", "1", NULL, NULL};
static const char *const TWICE[] = {"V", "1", "V", "2", NULL, NULL};

static const Row ROWS[] = {
    {"plain", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"no source", NULL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"no source, bad target", NULL, NULL, NULL, NULL, "main", "zz", 0, 0, 3},
    {"unnamed", "\n#error x\n#line 5\nx y;", NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"no code", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 2},
    {"no code, wrong", "x", "n", NULL, NULL, "main", "ps_4_0", 0, 0, 2},
    {"no errors", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 1},
    {"no errors, wrong", "x", NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 1},
    {"no outs", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 0},
    {"no outs, wrong", "x", "n", NULL, NULL, "main", "ps_4_0", 0, 0, 0},
    {"no start", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0, 0, 3},
    {"empty start", PIXEL, NULL, NULL, NULL, "", "ps_4_0", 0, 0, 3},
    {"other start", PIXEL, NULL, NULL, NULL, "other", "ps_4_0", 0, 0, 3},
    {"empty target", PIXEL, NULL, NULL, NULL, "main", "", 0, 0, 3},
    {"unknown target", PIXEL, NULL, NULL, NULL, "main", "ps_9_0", 0, 0, 3},
    {"unknown target, wrong", "x", NULL, NULL, NULL, "main", "ps_9_0", 0, 0, 3},
    {"upper target", PIXEL, NULL, NULL, NULL, "main", "PS_4_0", 0, 0, 3},
    {"space target", PIXEL, NULL, NULL, NULL, "main", "ps_4_0 ", 0, 0, 3},
    {"escaped target", PIXEL, NULL, NULL, NULL, "main", "a\x82\xa0\\\n%s", 0, 0, 3},
    {"effect 1", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 1, 3},
    {"effect 2", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 2, 3},
    {"effect all", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0xFFFFFFFF, 3},
    {"named", "x", "a.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, placed", "x", "C:\\q\\..\\a.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, accent", "x", "\xe9.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, accent, early", "\n #bogus\nx", "\xe9.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, accent, raised", "#error a\n#line 3 \"\xe9.b\"\n#error b\nx y z;", "\xe9.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, accent, late", "float4 main() : SV_Target { float a; return a; }", "\xe9.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"named, accent, warned", "float4 main(int a : A) : SV_Target { return float4(1,1,1,1).xy.xyxy + (float2)a.xxxx.xxxx.x; }", "\xe9.hlsl", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"empty name", "x", "", NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"empty source", "", NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"empty defines", PIXEL, NULL, NONE, NULL, "main", "ps_4_0", 0, 0, 3},
    {"defines", "float4 main() : SV_Target { return V; }", NULL, VALUE, NULL, "main", "ps_4_0", 0, 0, 3},
    {"no value", "float4 main() : SV_Target { return 0 W; }", NULL, VALUE, NULL, "main", "ps_4_0", 0, 0, 3},
    {"bad defines", PIXEL, NULL, WRONG, NULL, "main", "ps_4_0", 0, 0, 3},
    {"bad defines, bad target", PIXEL, NULL, WRONG, NULL, "main", "zz", 0, 0, 3},
    {"bad defines, bad flags", PIXEL, NULL, WRONG, NULL, "main", "ps_4_0", 0x40, 0, 3},
    {"twice defined", "float4 main() : SV_Target { return V; }", NULL, TWICE, NULL, "main", "ps_4_0", 0, 0, 3},
    {"include, no handler", "#include \"a.h\"\n" PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"include", "#include \"def.h\"\nfloat4 main() : SV_Target { return Q; }", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include twice", "#include \"def.h\"\n#include \"empty.h\"\nfloat4 main() : SV_Target { return Q; }", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, nested", "#include \"nest.h\"\n", "C:\\n.hlsl", NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong inside", "#include \"a.h\"\n" PIXEL, "C:\\n.hlsl", NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong before", "x y z;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong after", "#include \"def.h\"\nx y z;\n#include \"empty.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, late wrong", "float4 f() { return z; }\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, missing", "#include \"none.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, missing before", PIXEL "#include \"none.h\"\n", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, empty", "#include \"null0.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, bad target", "#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "zz", 0, 0, 3},
    {"include, after error", "#error x\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, after bad line", "#bogus\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, missing after wrong", "x y z;\n#include \"none.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, two missing", "#include \"none.h\"\n#include \"none2.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, message", "#include \"msg.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, by macro", "#include V\n" PIXEL, NULL, NAMED_FILE, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, no start", "#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, NULL, "ps_4_0", 0, 0, 3},
    {"include, self", "#include \"once.h\"\n#include \"once.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, open comment", "#include \"opencom.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, same twice", "#include \"def.h\"\n#include \"def.h\"\nfloat4 main() : SV_Target { return Q; }", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, refused flag", "#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0x40, 0, 3},
    {"include, warned", "#include \"def.h\"\n#define Q 6\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, warned, harsh", "#include \"def.h\"\n#define Q 6\n#include \"empty.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0x40000, 0, 3},
    {"include, pack", "#pragma pack_matrix(row_major)\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, then one later", "x y z;\nfloat a;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, then two", "x y z;\n#include \"def.h\"\nfloat a;\n#include \"empty.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, two in a row", "x y z;\n#include \"empty.h\"\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, inside", "x y z\n#include \"def.h\"\n;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, two inside", "x y z\n#include \"def.h\"\n;\n#include \"empty.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, late wrong, later", "float4 f() { return z; }\nfloat a;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong in body", "float4 f() { z;\n#include \"def.h\"\nreturn 1; }\n#include \"empty.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong words", "float float;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong words, inside", "float float\n#include \"def.h\"\n;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong words, touching", "float float\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, at the end", "float4 f() { return z; }" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, error", "x y z;\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, error later", "x y z;\nfloat a;\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, inside error", "x\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, second error", "x y\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, third error", "x y z\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, start", "x\n#include \"def.h\"\ny z;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong, second", "x y\n#include \"def.h\"\nz;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong value", "float a = z;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong value, inside", "float a = z\n#include \"def.h\"\n;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong value, sum", "float a = z +\n#include \"def.h\"\n1;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong value, sum error", "float a = z +\n#error e\n1;\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong in body, error", "float4 f() { z;\n#error e\nreturn 1; }\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong in body, later error", "float4 f() { z; 1;\n#error e\nreturn 1; }\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong in body, end error", "float4 f() { z; }\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong structure", "struct s { x y; };\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong structure, inside", "struct s { x y;\n#include \"def.h\"\n};\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong type later", "float a; x b;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong syntax", "float = 1;\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong syntax, error", "float a b;\n#error e\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong syntax in body", "float4 f() { return }\n#include \"def.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, wrong syntax, warned", "float = 1;\n#pragma odd\n#pragma odd\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"file name", "#include \"dir\\\\file.h\"\n" PIXEL, NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"bad define names", PIXEL, NULL, ODD, NULL, "main", "ps_4_0", 0, 0, 3},
    {"empty define name", PIXEL, NULL, BLANK, NULL, "main", "ps_4_0", 0, 0, 3},
    {"include, end", PIXEL "#include \"def.h\"", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"include, no entry", "#include \"def.h\"\n", NULL, NULL, &handler, "main", "ps_4_0", 0, 0, 3},
    {"standard", "#include \"def.h\"\nfloat4 main() : SV_Target { return Q; }", NULL, NULL, STANDARD, "main", "ps_4_0", 0, 0, 3},
    {"standard, missing", "#include \"none.h\"\n" PIXEL, NULL, NULL, STANDARD, "main", "ps_4_0", 0, 0, 3},
    {"harsh", "float4 main(float4 c : COLOR) : SV_Target { float2 a = c; return a.xyxy; }", NULL, NULL, NULL, "main", "ps_4_0", 0x40000, 0, 3},
    {"warning", "float4 main(float4 c : COLOR) : SV_Target { float2 a = c; return a.xyxy; }", NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
    {"warning, no errors", "float4 main(float4 c : COLOR) : SV_Target { float2 a = c; return a.xyxy; }", NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 1},
    {"message", "#pragma message(\"hello\")\n" PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
};

/* 名前の無いソースの、誤りの文での名前にある番地が、ソースの番地か。番地は実行ごとに違うので、確かめて消す。 */
static void masked(void *errors, const void *source) {
    static const char HEAD[] = "Shader@0x";
    char *text;
    DWORD i, k, size;
    if (errors == KEPT || errors == NULL) {
        return;
    }
    text = (char *)CALL0(errors, 3);
    size = CALL0(errors, 4);
    for (i = 0; i + sizeof HEAD + 7 < size; i++) {
        for (k = 0; k < sizeof HEAD - 1 && text[i + k] == HEAD[k]; k++) {
        }
        if (k < sizeof HEAD - 1) {
            continue;
        }
        for (k = 0; k < 8 && text[i + sizeof HEAD - 1 + k] == "0123456789ABCDEF"[(DWORD)source >> (28 - 4 * k) & 15]; k++) {
        }
        if (k == 8) {
            for (k = 0; k < 8; k++) {
                text[i + sizeof HEAD - 1 + k] = 's';
            }
        }
    }
}

/* 容器の頭の 20 バイトと大きさか、出力先の印を書く。 */
static void container(void *blob) {
    const unsigned char *bytes;
    DWORD i;
    if (blob == KEPT || blob == NULL) {
        say(blob == NULL ? "\r\n   none" : "\r\n   kept");
        return;
    }
    bytes = (const unsigned char *)CALL0(blob, 3);
    say("\r\n  ");
    hex(CALL0(blob, 4));
    for (i = 4; i < 20; i += 4) {
        hex(*(const DWORD *)(bytes + i));
    }
    CALL0(blob, 2);
}

/* 答えと最後のエラーと、取り込みの数と、出力先に書いた物を書く。 */
static void told(DWORD result, void *code, void *errors) {
    DWORD error = GetLastError();
    hex(result);
    hex(error);
    if (opens != 0) {
        say(" files");
        hex(opens);
        hex(closes);
    }
    container(code);
    reveal("\r\n  ", errors);
    say("\r\n");
    flush();
    opens = closes = 0;
    SetLastError(0x1234);
}

static void row(const Row *own) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    say(own->what);
    result = D3DCompile(own->source, own->source == NULL ? 0 : length(own->source), own->name, own->defines, own->include, own->start, own->target, own->flags, own->effect,
                        own->outs & 1 ? &code : NULL, own->outs & 2 ? &errors : NULL);
    masked(errors, own->source);
    told(result, code, errors);
}

/* 読めないか書けない番地を渡す。 */
static DWORD placed;

static void try_place(void) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    if (placed >= 9) {
        result = D3DCompile((const void *)(placed == 9 ? 4 : 0), 8, NULL, NULL, NULL, "main", placed == 11 ? "ps_4_0" : "zz", placed == 11 ? 0x40 : 0, 0, &code, &errors);
    } else if (placed < 2) {
        result = D3DCompile((const void *)(placed * 4), 8, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, &code, &errors);
    } else if (placed == 5) {
        result = D3DCompileFromFile(L"good.hlsl", NULL, NULL, "main", NULL, 0, 0, &code, &errors);
    } else if (placed == 6) {
        result = D3DCompileFromFile(L"none.hlsl", NULL, NULL, "main", NULL, 0, 0, &code, &errors);
    } else if (placed == 7) {
        result = D3DCompileFromFile((const WCHAR *)4, NULL, NULL, "main", "ps_4_0", 0, 0, &code, &errors);
    } else if (placed == 8) {
        result = D3DCompile2(PIXEL, sizeof PIXEL - 1, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 1, (const void *)4, 4, &code, &errors);
    } else if (placed == 2) {
        result = D3DCompile(PIXEL, sizeof PIXEL - 1, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, (void **)4, &errors);
    } else {
        result = D3DCompile(placed == 3 ? PIXEL : "x", placed == 3 ? sizeof PIXEL - 1 : 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, &code, (void **)4);
    }
    told(result, code, errors);
}

/* 読めない引数。`tried` の行を、例外を見られるようにして呼ぶ。 */
static const Row *tried;

static void try_row(void) {
    row(tried);
}

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    say(" fault");
    hex(record->code);
    hex(record->info[0]);
    hex(record->info[1]);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void faults(void) {
    static const char *const NAMED[] = {(const char *)4, "0.5", NULL, NULL};
    static const char *const VALUED[] = {"V", (const char *)4, NULL, NULL};
    static const Row BAD[] = {
        {"no target", PIXEL, NULL, NULL, NULL, "main", NULL, 0, 0, 3},
        {"no target, no start", PIXEL, NULL, NULL, NULL, NULL, NULL, 0, 0, 3},
        {"no target, wrong", "x", "n", NULL, NULL, "main", NULL, 0, 0, 3},
        {"no target, flags", PIXEL, NULL, NULL, NULL, "main", NULL, 0x40, 0, 3},
        {"no start, bad target", PIXEL, NULL, NULL, NULL, NULL, "zz", 0, 0, 3},
        {"no start, flags", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0x40, 0, 3},
        {"no start, both names", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0xC00000, 0, 3},
        {"no start, both modes", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0x1800, 0, 3},
        {"no start, alias", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0x80000, 0, 3},
        {"no start, old target", PIXEL, NULL, NULL, NULL, NULL, "ps_1_1", 0, 0, 3},
        {"library", PIXEL, NULL, NULL, NULL, "main", "lib_4_0", 0, 0, 3},
        {"library, flags", PIXEL, NULL, NULL, NULL, "main", "lib_4_0", 0x40, 0, 3},
        {"effect 4", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 4, 3},
        {"effect 3", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 3, 3},
        {"effect 8", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 8, 3},
        {"effect 10", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 16, 3},
        {"effect 80000000", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0x80000000, 3},
        {"bad name place, bad target", PIXEL, (const char *)4, NULL, NULL, "main", "zz", 0, 0, 3},
        {"bad defines place, bad target", PIXEL, NULL, (const void *)4, NULL, "main", "zz", 0, 0, 3},
        {"bad target place", PIXEL, NULL, NULL, NULL, "main", (const char *)4, 0, 0, 3},
        {"bad start place", PIXEL, NULL, NULL, NULL, (const char *)4, "ps_4_0", 0, 0, 3},
        {"bad start place, wrong", "x", "n", NULL, NULL, (const char *)4, "ps_4_0", 0, 0, 3},
        {"bad start place, effect 30", PIXEL, NULL, NULL, NULL, (const char *)4, "ps_4_0", 0, 0x30, 3},
        {"bad name place", PIXEL, (const char *)4, NULL, NULL, "main", "ps_4_0", 0, 0, 3},
        {"bad defines place", PIXEL, NULL, (const void *)4, NULL, "main", "ps_4_0", 0, 0, 3},
        {"bad define place", PIXEL, NULL, NAMED, NULL, "main", "ps_4_0", 0, 0, 3},
        {"bad value place", PIXEL, NULL, VALUED, NULL, "main", "ps_4_0", 0, 0, 3},
        {"bad handler place, unused", PIXEL, NULL, NULL, (const void *)4, "main", "ps_4_0", 0, 0, 3},
    };
    static const char *const PARTS[] = {"no source, sized", "bad source place", "bad code place", "bad errors place", "bad errors place, wrong", "file, no target", "file, missing, no target", "file, bad name place", "bad second place", "bad source place, bad target", "no source, sized, bad target", "no source, sized, flags"};
    DWORD i;
    Registration frame;
    for (i = 0; i < SOME(BAD); i++) {
        tried = &BAD[i];
        if (attempt(&frame, on_fault, try_row) != 0) {
            say("\r\n");
            flush();
        }
    }
    for (i = 0; i < SOME(PARTS); i++) {
        say(PARTS[i]);
        placed = i;
        if (attempt(&frame, on_fault, try_place) != 0) {
            say("\r\n");
            flush();
        }
    }
}

/* D3DCompile2 の、足した引数。 */
static void second(DWORD more, const void *data, DWORD bytes, const char *source, const char *target) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    say("second");
    hex(more);
    hex(data != NULL);
    hex(bytes);
    hex(source != NULL);
    result = D3DCompile2(source, source == NULL ? 0 : length(source), "n", NULL, NULL, "main", target, 0, 0, more, data, bytes, &code, &errors);
    told(result, code, errors);
}

/* 二つのテクスチャを、宣言とは違う順の番号で読む。 */
#define PAIR "Texture2D t : register(t3); Texture2D u; SamplerState s; float4 k; float4 main(float4 c : COLOR) : SV_Target { return t.Sample(s, c.xy) + u.Sample(s, c.xy) * k; }\n"
/* 同じ名前のテクスチャが、違う番号になる。 */
#define TRIO "Texture2D v; Texture2D u; Texture2D t; SamplerState s; float4 j; float4 k; float4 main(float4 c : COLOR) : SV_Target { return v.Sample(s, c.xy) + t.Sample(s, c.xy) + u.Sample(s, c.xy) * k; }\n"

/* D3DCompile2 の、比べる相手の容器を渡す呼び出し。 */
typedef struct {
    const char *what;
    const char *source;
    DWORD size;
    const char *name;
    const void *defines;
    const void *include;
    const char *start;
    const char *target;
    DWORD flags;
    DWORD effect;
    const void *data;
    DWORD bytes;
} Match;

/* 相手 `data` を旗 `more` で渡す。 */
static void against(const Match *own, DWORD more) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    say(own->what);
    hex(more);
    hex(own->bytes);
    result = D3DCompile2(own->source, own->size, own->name, own->defines, own->include, own->start, own->target, own->flags, own->effect, more, own->data, own->bytes, &code, &errors);
    told(result, code, errors);
}

/* 例外を見られるようにして呼ぶ行。 */
static const Match *matched;

static void try_match(void) {
    against(matched, 1);
}

/* 比べる相手の容器。壊れた物と、読めない番地と、正しい物。 */
static void matches(void) {
    static const DWORD ZERO[16];
    static const Match BAD[] = {
        {"broken, wrong", "x", 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, other start", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "none", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, no start", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, NULL, "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad target", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "zz", 0, 0, ZERO, 4},
        {"broken, library", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "lib_4_0", 0, 0, ZERO, 4},
        {"broken, flags", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0x40, 0, ZERO, 4},
        {"broken, effect", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0x30, ZERO, 4},
        {"broken, no size", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 0},
        {"broken, long", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 64},
        {"broken, bad defines", PIXEL, sizeof PIXEL - 1, "n", WRONG, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, include", "#include \"def.h\"\n" PIXEL, sizeof PIXEL + 17, "n", NULL, &handler, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, no source", NULL, 0, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, no source, sized", NULL, 4, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad source place", (const char *)4, 8, "n", NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad name place", PIXEL, sizeof PIXEL - 1, (const char *)4, NULL, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad defines place", PIXEL, sizeof PIXEL - 1, "n", (const void *)4, NULL, "main", "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad start place", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, (const char *)4, "ps_4_0", 0, 0, ZERO, 4},
        {"broken, bad target place", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", (const char *)4, 0, 0, ZERO, 4},
        {"bad place, short", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 31},
        {"bad place", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, bad target", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "zz", 0, 0, (const void *)4, 64},
        {"bad place, no start", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, NULL, "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, flags", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0x40, 0, (const void *)4, 64},
        {"bad place, bad defines", PIXEL, sizeof PIXEL - 1, "n", WRONG, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, bad source place", (const char *)4, 8, "n", NULL, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, bad name place", PIXEL, sizeof PIXEL - 1, (const char *)8, NULL, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, bad defines place", PIXEL, sizeof PIXEL - 1, "n", (const void *)8, NULL, "main", "ps_4_0", 0, 0, (const void *)4, 64},
        {"bad place, bad start place", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, (const char *)8, "ps_4_0", 0, 0, (const void *)4, 64},
    };
    static const char *const MATES[] = {PIXEL, PAIR, TRIO};
    static DWORD copy[256];
    Match one = {"match", PIXEL, sizeof PIXEL - 1, "n", NULL, NULL, "main", "ps_4_0", 0, 0, NULL, 0};
    Registration frame;
    void *made[SOME(MATES)], *errors;
    const DWORD *words;
    DWORD i, k, more, size;
    for (i = 0; i < SOME(BAD); i++) {
        matched = &BAD[i];
        if (attempt(&frame, on_fault, try_match) != 0) {
            say("\r\n");
            flush();
        }
    }
    for (i = 0; i < SOME(MATES); i++) {
        hex(D3DCompile(MATES[i], length(MATES[i]), "n", NULL, NULL, "main", "ps_4_0", 0, 0, &made[i], &errors));
    }
    say("\r\n");
    for (i = 0; i < SOME(MATES); i++) {
        one.data = (const void *)CALL0(made[i], 3);
        one.bytes = CALL0(made[i], 4);
        for (k = 0; k < SOME(MATES); k++) {
            one.source = MATES[k];
            one.size = length(MATES[k]);
            for (more = 1; more < 8; more++) {
                against(&one, more);
            }
        }
    }
    words = (const DWORD *)CALL0(made[0], 3);
    size = CALL0(made[0], 4);
    one.what = "match, wrong";
    one.data = words;
    one.bytes = size;
    one.source = "x";
    one.size = 1;
    against(&one, 1);
    one.source = PIXEL;
    one.size = sizeof PIXEL - 1;
    one.what = "cut";
    for (i = 0; i <= size + 4; i += i == 40 ? size - 44 : 4) {
        one.bytes = i;
        against(&one, 1);
    }
    for (i = 0; i < size / 4; i++) {
        copy[i] = words[i];
    }
    one.what = "bent";
    one.data = copy;
    one.bytes = size;
    for (i = 0; i <= 16; i++) {
        k = i == 16 ? size / 4 - 1 : i;
        copy[k] ^= 1;
        hex(k);
        against(&one, 1);
        copy[k] ^= 1;
    }
    for (i = 0; i < SOME(MATES); i++) {
        CALL0(made[i], 2);
    }
}

/* D3DCompileFromFile。 */
static void filed(const char *what, const WCHAR *name, const void *include, const char *start, const char *target, DWORD flags, DWORD outs) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    say(what);
    result = D3DCompileFromFile(name, NULL, include, start, target, flags, 0, outs & 1 ? &code : NULL, outs & 2 ? &errors : NULL);
    told(result, code, errors);
}

static void place(const char *name, const char *data) {
    HANDLE file = CreateFileA(name, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written;
    WriteFile(file, data, length(data), &written, NULL);
    CloseHandle(file);
}

static void files(void) {
    filed("file", L"good.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, whole name", L"C:\\sake-d3dcompargs\\good.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, no name", NULL, NULL, "main", "ps_4_0", 0, 3);
    filed("file, missing", L"none.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, missing, bad target", L"none.hlsl", NULL, "main", "zz", 0, 3);
    filed("file, missing, no outs", L"none.hlsl", NULL, "main", "ps_4_0", 0, 0);
    filed("file, directory", L"sub", NULL, "main", "ps_4_0", 0, 3);
    filed("file, empty", L"empty.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, wrong", L"wrong.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, wrong, whole name", L"C:\\sake-d3dcompargs\\sub\\..\\wrong.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, include, no handler", L"sub\\with.hlsl", NULL, "main", "ps_4_0", 0, 3);
    filed("file, include, standard", L"sub\\with.hlsl", STANDARD, "main", "ps_4_0", 0, 3);
    filed("file, include, handler", L"sub\\with.hlsl", &handler, "main", "ps_4_0", 0, 3);
    filed("file, no start", L"good.hlsl", NULL, NULL, "ps_4_0", 0, 3);
    filed("file, accent", ACCENT, NULL, "main", "ps_4_0", 0, 3);
    filed("file, accent, early", ACCENT_EARLY, NULL, "main", "ps_4_0", 0, 3);
    filed("file, no code", L"good.hlsl", NULL, "main", "ps_4_0", 0, 2);
    filed("file, no errors", L"good.hlsl", NULL, "main", "ps_4_0", 0, 1);
    filed("file, bad flags", L"good.hlsl", NULL, "main", "ps_4_0", 0x40, 3);
}

/* 効果の旗。まとまりと、残りのビットを一つずつ。 */
static void effects(void) {
    static const Row MIXED[] = {
        {"effect all, wrong", "x", "n", NULL, NULL, "main", "ps_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, no start", PIXEL, NULL, NULL, NULL, NULL, "ps_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, missing start", PIXEL, "n", NULL, NULL, "none", "ps_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, bad target", PIXEL, NULL, NULL, NULL, "main", "zz", 0, 0xFFFFFFFF, 3},
        {"effect all, library", PIXEL, NULL, NULL, NULL, "main", "lib_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, flags", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0x40, 0xFFFFFFFF, 3},
        {"effect all, vertex", "float4 main(float4 c : COLOR) : SV_Position { return c; }", NULL, NULL, NULL, "main", "vs_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, empty", "", "n", NULL, NULL, "main", "ps_4_0", 0, 0xFFFFFFFF, 3},
        {"effect all, no code", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0xFFFFFFFF, 2},
        {"effect 30, warning", "float4 main(float4 c : COLOR) : SV_Target { float2 a = c; return a.xyxy; }", "n", NULL, NULL, "main", "ps_4_0", 0, 0x30, 3},
        {"effect 30, wrong start place", "x", "n", NULL, NULL, (const char *)4, "ps_4_0", 0, 0x30, 3},
        {"effect 30, semantic", "float4 main(float4 c : COLOR) : NOTHING { return c; }", "n", NULL, NULL, "main", "ps_4_0", 0, 0x30, 3},
        {"effect 10, 40", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0x50, 3},
        {"effect 20, 40", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0x60, 3},
        {"effect low", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0xFFFF, 3},
        {"effect high", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0xFFFF0000, 3},
        {"effect 1f", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0x1F, 3},
    };
    Row one = {"effect bit", PIXEL, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, 3};
    DWORD i;
    for (i = 0; i < SOME(MIXED); i++) {
        row(&MIXED[i]);
    }
    for (i = 5; i < 31; i++) {
        hex(i);
        one.effect = 1u << i;
        row(&one);
    }
}

void entry(void) {
    static const char DATA[4];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(PLACE, NULL);
    SetCurrentDirectoryA(PLACE);
    CreateDirectoryA("sub", NULL);
    place("good.hlsl", PIXEL);
    place("\351.h", "\nx y z;\n");
    place("\351.f", "\n #bogus\nx y z;\n");
    place("empty.hlsl", "");
    place("wrong.hlsl", "\nx y z;\n");
    place("def.h", "#define Q 5\n");
    place("sub\\with.hlsl", "#include \"part.h\"\n" PIXEL "x");
    place("sub\\part.h", "static float q;\n");
    SetLastError(0x1234);
    for (i = 0; i < SOME(ROWS); i++) {
        row(&ROWS[i]);
    }
    second(0, NULL, 0, PIXEL, "ps_4_0");
    second(1, NULL, 0, PIXEL, "ps_4_0");
    second(2, NULL, 0, PIXEL, "ps_4_0");
    second(4, NULL, 0, PIXEL, "ps_4_0");
    second(7, NULL, 0, PIXEL, "ps_4_0");
    second(8, NULL, 0, PIXEL, "ps_4_0");
    second(0x80000000, NULL, 0, PIXEL, "ps_4_0");
    second(0, DATA, 0, PIXEL, "ps_4_0");
    second(0, DATA, 4, PIXEL, "ps_4_0");
    second(0, NULL, 4, PIXEL, "ps_4_0");
    second(1, DATA, 4, PIXEL, "ps_4_0");
    second(1, DATA, 4, PIXEL, "vs_4_0");
    second(8, NULL, 0, NULL, "ps_4_0");
    second(8, NULL, 0, PIXEL, "zz");
    second(0, DATA, 4, "x", "zz");
    files();
    faults();
    matches();
    effects();
    DeleteFileA("good.hlsl");
    DeleteFileA("\351.h");
    DeleteFileA("\351.f");
    DeleteFileA("empty.hlsl");
    DeleteFileA("wrong.hlsl");
    DeleteFileA("def.h");
    DeleteFileA("sub\\with.hlsl");
    DeleteFileA("sub\\part.h");
    RemoveDirectoryA("sub");
    SetCurrentDirectoryA("C:\\");
    RemoveDirectoryA(PLACE);
    flush();
    ExitProcess(42);
}

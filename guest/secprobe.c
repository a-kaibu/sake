/* D3DCompile・D3DCompile2・D3DCompileFromFile の引数の扱い: 答え・最後のエラー・取り込み・出力先に書いた物を書く。 */
#include "d3dinc.h"
#include "sehseen.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);
IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompile2(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, DWORD more, const void *data, DWORD bytes, void **code, void **errors);
IMPORT DWORD WINAPI D3DCompileFromFile(const WCHAR *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);

/* 測定のファイルを置くディレクトリ。 */
IMPORT DWORD WINAPI D3DStripShader(const void *data, DWORD size, DWORD flags, void **blob);
#define PLACE "C:\\sake-d3dcompargs"
/* 画素の入口の関数。 */
#define PIXEL "float4 main(float4 c : COLOR) : SV_Target { return c; }\n"

/* é の付いた名前。 */
static const WCHAR ACCENT[] = {0xE9, '.', 'h', 0};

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


#define TEX "Texture2D t : register(t3); Texture2D u; SamplerState s; float4 k; float4 main(float4 c : COLOR) : SV_Target { return t.Sample(s, c.xy) + u.Sample(s, c.xy) * k; }\n"
#define UTEX "Texture2D v; Texture2D u; Texture2D t; SamplerState s; float4 j; float4 k; float4 main(float4 c : COLOR) : SV_Target { return v.Sample(s, c.xy) + t.Sample(s, c.xy) + u.Sample(s, c.xy) * k; }\n"
static void more(const char *what, DWORD flags, const void *data, DWORD bytes, const char *source, const char *start, const char *target, DWORD set, DWORD effect) {
    void *code = KEPT, *errors = KEPT;
    DWORD result;
    say(what); hex(flags); say(" "); say(target); hex(bytes);
    result = D3DCompile2(source, length(source), "n", NULL, NULL, start, target, set, effect, flags, data, bytes, &code, &errors);
    told(result, code, errors);
}

#define U5 "RWTexture2D<float4> t : register(u3); float4 main(float4 c : SV_Position) : SV_Target { t[uint2(c.xy)] = c; return c; }\n"
#define V5 "RWTexture2D<float4> v; RWTexture2D<float4> t; float4 main(float4 c : SV_Position) : SV_Target { v[uint2(c.xy)] = c.x; t[uint2(c.xy)] = c; return c; }\n"
#define C5 "RWTexture2D<float4> t : register(u2); [numthreads(1,1,1)] void main(uint3 c : SV_DispatchThreadID) { t[c.xy] = 1; }\n"
#define B5 "cbuffer A { float4 a; }; cbuffer B : register(b5) { float4 b; }; Texture2D t; SamplerState s; float4 main(float4 c : SV_Position) : SV_Target { return a + b + t.Sample(s, c.xy); }\n"
#define B4 "cbuffer B { float4 b; }; Texture2D q; Texture2D t; SamplerState z; SamplerState s; float4 main(float4 c : SV_Position) : SV_Target { return b * q.Sample(z, c.xy) + t.Sample(s, c.xy); }\n"
static void *made(const char *source, const char *target) {
    void *a = NULL, *e = NULL;
    say(target); hex(D3DCompile(source, length(source), "n", NULL, NULL, "main", target, 0, 0, &a, &e)); say("\r\n");
    return a;
}
static const void *at; static DWORD span; static const char *from; static DWORD many; static const void *how;
static void try_more(void) {
    void *code = KEPT, *errors = KEPT;
    DWORD result = D3DCompile2(from, many, "n", NULL, how, "main", "ps_4_0", 0, 0, 1, at, span, &code, &errors);
    told(result, code, errors);
}
void entry(void) {
    static const char *const SOURCES[] = {U5, V5, C5, B5, B4, PIXEL};
    static const char *const TARGETS[] = {"ps_5_0", "ps_5_0", "cs_5_0", "ps_5_0", "ps_4_0", "ps_5_0"};
    static const DWORD EMPTY[8];
    static DWORD copy[1024];
    void *all[6];
    void *strip;
    DWORD i, j, k, n; const DWORD *w;
    Registration frame;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(PLACE, NULL);
    SetCurrentDirectoryA(PLACE);
    SetLastError(0x1234);
    for (i = 0; i < 6; i++) all[i] = made(SOURCES[i], TARGETS[i]);
    for (i = 0; i < 6; i++) for (j = 0; j < 6; j++) {
        say("base"); hex(j); say("\r\n");
        more("b", 0, NULL, 0, SOURCES[j], "main", TARGETS[j], 0, 0);
        for (k = 1; k < 8; k++) {
            say("pair"); hex(i); hex(j);
            more("p", k, (const void *)CALL0(all[i], 3), CALL0(all[i], 4), SOURCES[j], "main", TARGETS[j], 0, 0);
        }
    }
    for (i = 0; i < 2; i++) {
        strip = NULL;
        say("strip"); hex(D3DStripShader((const void *)CALL0(all[i], 3), CALL0(all[i], 4), 1, &strip)); say("\r\n");
        for (k = 1; k < 8; k++) { say("stripped"); hex(i); more("", k, (const void *)CALL0(strip, 3), CALL0(strip, 4), V5, "main", "ps_5_0", 0, 0);
          more("", k, (const void *)CALL0(strip, 3), CALL0(strip, 4), PIXEL, "main", "ps_4_0", 0, 0); }
        w = (const DWORD *)CALL0(strip, 3);
        say("words");
        for (n = 0; n < CALL0(strip, 4) / 4; n++) hex(w[n]);
        say("\r\n");
    }
    from = "#include \"def.h\"\n" PIXEL; many = length(from); how = &handler; at = EMPTY; span = 4;
    say("include broken"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");
    from = NULL; many = 0;
    say("null source"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");
    from = (const char *)4; many = 8;
    say("bad source"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");
    from = PIXEL; many = length(PIXEL); how = (const void *)4;
    say("bad handler"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");
    how = NULL; at = (const void *)4; span = 0x40;
    say("bad data"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");
    from = "#include \"def.h\"\n" PIXEL; many = length(from); how = &handler; at = (const void *)CALL0(all[5], 3); span = CALL0(all[5], 4);
    say("include good"); if (attempt(&frame, on_fault, try_more) != 0) say("\r\n");

    (void)copy;
    flush();
    ExitProcess(42);
}

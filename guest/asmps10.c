/*
 * D3DXAssembleShader (d3dx9_35.dll) のピクセルシェーダー 1.0 の測定 (体験版 e155、NeXAS の三本のシェーダー)。
 *
 * 行ごとに、返す値・最後のエラー・出来たバッファの大きさと全ての語、失敗したときの知らせの文を書く。初めの三本は体験版の
 * 文そのまま。後は、区切り・大文字・注釈・数の書き方・知らない命令や登録の失敗を一つずつ問う。
 */
#include "out.h"
#include "sehseen.h"

typedef long HRESULT;

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT HRESULT WINAPI D3DXAssembleShader(const char *source, DWORD length, const void *defines, void *include, DWORD flags,
                                         void **shader, void **messages);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef void *(WINAPI *POINTER)(void *self);
typedef HRESULT(WINAPI *QUERY)(void *self, const void *iid, void **found);

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static DWORD text_length(const char *text) {
    DWORD length = 0;
    while (text[length] != 0) {
        length++;
    }
    return length;
}

static DWORD size_of(void *blob) {
    return ((COUNT)(*(void ***)blob)[4])(blob);
}

static void *bytes_of(void *blob) {
    return ((POINTER)(*(void ***)blob)[3])(blob);
}

static void assemble_with(const char *name, const char *source, DWORD length, DWORD flags, int with_shader, int with_messages) {
    void *shader = (void *)0xAAAAAAAAu;
    void *messages = (void *)0xAAAAAAAAu;
    HRESULT hr;
    DWORD error;
    DWORD i;
    SetLastError(1234);
    hr = D3DXAssembleShader(source, length, NULL, NULL, flags, with_shader ? &shader : NULL, with_messages ? &messages : NULL);
    error = GetLastError();
    put(name);
    field("=", (DWORD)hr);
    field(" error=", error);
    field(" shader=", (DWORD)shader == 0xAAAAAAAAu ? 2u : shader != NULL);
    field(" messages=", (DWORD)messages == 0xAAAAAAAAu ? 2u : messages != NULL);
    put("\r\n");
    if (hr == 0 && with_shader && shader != NULL) {
        const DWORD *words = bytes_of(shader);
        DWORD size = size_of(shader);
        field("  size=", size);
        for (i = 0; i < size / 4; i++) {
            put(i % 8 == 0 ? "\r\n    " : " ");
            put_hex(words[i]);
        }
        put("\r\n");
        field("  release=", ((COUNT)(*(void ***)shader)[2])(shader));
        put("\r\n");
    }
    if (with_messages && messages != NULL && (DWORD)messages != 0xAAAAAAAAu) {
        const char *text = bytes_of(messages);
        field("  message size=", size_of(messages));
        put(" text=");
        put(text);
        put("\r\n");
        ((COUNT)(*(void ***)messages)[2])(messages);
    }
}

static void assemble(const char *name, const char *source) {
    assemble_with(name, source, text_length(source), 0, 1, 1);
}

/* NULL の IID や出力先での照会。 */
static void *asked;
static const void *asked_iid;
static void **asked_out;
static DWORD asked_result;

static void ask(void) {
    asked_result = (DWORD)((QUERY)(*(void ***)asked)[0])(asked, asked_iid, asked_out);
}

static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *raised, void *dispatcher) {
    (void)raised;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    field(" raised=", record->code);
    field(" write=", record->info[0]);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void query_null(const char *name, void *blob, const void *iid, int with_out) {
    Registration frame;
    void *found = (void *)0xAAAAAAAAu;
    asked = blob;
    asked_iid = iid;
    asked_out = with_out ? &found : NULL;
    put(name);
    if (attempt(&frame, on_raise, ask) == 0) {
        field(" result=", asked_result);
    }
    field(" found=", (DWORD)found);
    put("\r\n");
}

void entry(void) {
    static const char simple[] = "ps.1.0\nmov r0, c0\n";
    static const DWORD unknown[4] = {0, 0, 0x000000C0u, 0x46000000u};
    static const DWORD buffer_iid[4] = {0x8BA5FB08u, 0x40E25195u, 0x980D58ACu, 0x02013A9Cu};
    static const DWORD other[4] = {0x12345678u, 0x9ABCDEF0u, 0x11223344u, 0x55667788u};
    void *blob = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("asmps10: start\r\n");
    assemble("gray", "ps.1.0\t\tdef c0, 0.299f, 0.587f, 0.114f, 0.0f\t\ttex t0\t\tdp3 r0.rgb, t0, c0\t\tmov r0.a, t0.a");
    assemble("tint", "ps.1.0\t\tdef c0, 0.299f, 0.587f, 0.114f, 0.0f\t\ttex t0\t\tdp3 r1.rgb, t0, c0\t\tmul r0.rgb, r1, c1\t\tmov r0.a, t0.a");
    assemble("invert", "ps.1.0\t\tdef c0, 1.0f, 1.0f, 1.0f, 0.0f\t\ttex t0\t\tsub r1, c0, t0\t\tmul r0, c1, r1\t\tadd r0, t0, r0\t\tmov r0.a, t0.a");
    assemble("mask.xyz", "ps.1.0\ndef c0, 1, 2, 3, 4\ndp3 r0.xyz, c0, c0\nmov r0.w, c0.w\n");
    assemble("underscore", "ps_1_0\nmov r0, c0\n");
    assemble("upper", "PS.1.0\nMOV R0, C0\n");
    assemble("comment", "ps.1.0 // first\n; second\nmov r0, c0 /* third */\n");
    assemble("numbers", "ps.1.0\ndef c0, -1.5f, .5, 1e-3, +2\nmov r0, c0\n");
    assemble("all_ops", "ps.1.0\ntex t0\ntex t1\nadd r0, t0, t1\nsub r1, r0, v0\nmul r0, r1, c7\ndp3 r1, r0, v1\nmov r0, r1\n");
    assemble("mask.a", "ps.1.0\nmov r0.rgb, c0\nmov r0.a, c0\n");
    assemble("mask.rgba", "ps.1.0\nmov r0.rgba, c0.rgba\n");
    assemble("bad.name", "ps.1.0\nfoo r0, c0\n");
    assemble("bad.register", "ps.1.0\nmov r9, c0\n");
    assemble("bad.count", "ps.1.0\nmov r0\n");
    assemble("no_version", "mov r0, c0\n");
    assemble("version_only", "ps.1.0\n");
    assemble("empty", "");
    assemble("two_constants", "ps.1.0\nadd r0, c0, c1\n");
    assemble("unread", "ps.1.0\nmov r0, r1\n");
    assemble("end.tab", "ps.1.0\t\t");
    assemble("end.partial", "ps.1.0\nmov r0.rgb, c0\n");
    assemble("end.partial_alpha", "ps.1.0\nmov r0.a, c0\n\n");
    assemble("read.partial", "ps.1.0\nmov r1.rgb, c0\nmov r0, r1\n");
    assemble("read.masked", "ps.1.0\nmov r1.rgb, c0\nmov r0.rgb, r1\nmov r0.a, c0\n");
    assemble("read.alpha", "ps.1.0\nmov r1.rgb, c0\nmov r0, r1.a\n");
    assemble("read.dp3", "ps.1.0\nmov r1.a, c0\ndp3 r0, r1, c0\n");
    assemble("read.two", "ps.1.0\nadd r0, r0, r1\n");
    assemble("read.twice", "ps.1.0\nmov r0, r1\nmov r0, r1\n");
    assemble("read.texture", "ps.1.0\nmov r0, t0\n");
    assemble("write.temp2", "ps.1.0\nmov r2, c0\nmov r0, c0\n");
    assemble("write.constant", "ps.1.0\nmov c0, c1\nmov r0, c0\n");
    assemble("write.texture", "ps.1.0\ntex t0\nmov t0, c1\nmov r0, t0\n");
    assemble("read.constant7", "ps.1.0\nmov r0, c7\n");
    assemble("read.constant8", "ps.1.0\nmov r0, c8\n");
    assemble("read.color2", "ps.1.0\nmov r0, v2\n");
    assemble("tex.texture4", "ps.1.0\ntex t4\nmov r0, c0\n");
    assemble("tex.late", "ps.1.0\nmov r0, c0\ntex t0\nadd r0, r0, t0\n");
    assemble("tex.twice", "ps.1.0\ntex t0\ntex t0\nmov r0, t0\n");
    assemble("tex.order", "ps.1.0\ntex t1\ntex t0\nadd r0, t0, t1\n");
    assemble("dp3.alpha", "ps.1.0\nmov r0, c0\ndp3 r0.a, c0, c0\n");
    assemble("eight", "ps.1.0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\n");
    assemble("nine", "ps.1.0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\nmov r0, c0\n");
    assemble("def.late", "ps.1.0\nmov r0, c0\ndef c0, 1, 2, 3, 4\n");
    assemble("def.twice", "ps.1.0\ndef c0, 1, 2, 3, 4\ndef c0, 5, 6, 7, 8\nmov r0, c0\n");
    assemble("def.short", "ps.1.0\ndef c0, 1, 2, 3\nmov r0, c0\n");
    assemble("no_comma", "ps.1.0\nmov r0 c0\n");
    assemble("extra", "ps.1.0\nmov r0, c0, c1\n");
    assemble("mask.rb", "ps.1.0\nmov r0.rb, c0\nmov r0, c0\n");
    assemble("swizzle.rgb", "ps.1.0\nmov r0, c0.rgb\n");
    assemble("swizzle.b", "ps.1.0\nmov r0, c0.b\n");
    assemble("version.late", "\n\nps.1.0\nmov r0, c0\n");
    assemble("no_version.late", "\n\nmov r0, c0\n");
    assemble("number.many", "ps.1.0\ndef c0, 0.1f, 123456789, 16777217, 3.4e10f\nmov r0, c0\n");
    assemble("number.small", "ps.1.0\ndef c0, 1.17549421e-38, 1e-45, 0.30000001192092896, -0.0\nmov r0, c0\n");
    assemble("number.dot", "ps.1.0\ndef c0, 1., 1.f, 2f, 1E+2F\nmov r0, c0\n");
    assemble_with("simple.with_nul", simple, sizeof simple, 0, 1, 1);
    assemble_with("simple.short", simple, 7, 0, 1, 1);
    assemble_with("simple.no_messages", simple, sizeof simple - 1, 0, 1, 0);
    assemble_with("simple.no_shader", simple, sizeof simple - 1, 0, 0, 1);
    assemble_with("simple.skip_validation", simple, sizeof simple - 1, 2, 1, 1);
    assemble_with("bad.no_messages", "ps.1.0\nfoo\n", 11, 0, 1, 0);
    assemble_with("null", NULL, 0, 0, 1, 1);
    if (D3DXAssembleShader(simple, sizeof simple - 1, NULL, NULL, 0, &blob, NULL) == 0) {
        void *found = (void *)0xAAAAAAAAu;
        put("buffer");
        field(" addref=", ((COUNT)(*(void ***)blob)[1])(blob));
        field(" release=", ((COUNT)(*(void ***)blob)[2])(blob));
        field(" unknown=", (DWORD)((QUERY)(*(void ***)blob)[0])(blob, unknown, &found));
        field(" same=", found == blob);
        found = (void *)0xAAAAAAAAu;
        field(" iid=", (DWORD)((QUERY)(*(void ***)blob)[0])(blob, buffer_iid, &found));
        field(" same=", found == blob);
        found = (void *)0xAAAAAAAAu;
        field(" other=", (DWORD)((QUERY)(*(void ***)blob)[0])(blob, other, &found));
        field(" found=", (DWORD)found);
        field(" references=", ((COUNT)(*(void ***)blob)[2])(blob));
        put("\r\n");
        query_null("query.null_out", blob, buffer_iid, 0);
        query_null("query.other_null_out", blob, other, 0);
        query_null("query.null_iid", blob, NULL, 1);
        query_null("query.null_both", blob, NULL, 0);
    }
    put("asmps10: end\r\n");
    ExitProcess(42);
}

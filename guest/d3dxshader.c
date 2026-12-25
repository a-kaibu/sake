/*
 * シェーダーのコードを読む D3DX 9 の関数 (d3dx9_35.dll): D3DXGetShaderSize・D3DXGetShaderVersion・D3DXFindShaderComment・
 * D3DXGetShaderSamplers・D3DXGetShaderInputSemantics・D3DXGetShaderOutputSemantics。
 *
 * 版ごとのコードを手で組み、返す値と出力を書く。出力の番地はコードの先頭からの位置で書く。番地 0 や終わりの無いコードの呼び出しは、
 * 例外が起きればその番号を書く。
 */
#include "out.h"
#include "guard.h"

typedef long HRESULT;
typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT DWORD WINAPI D3DXGetShaderSize(const DWORD *code);
IMPORT DWORD WINAPI D3DXGetShaderVersion(const DWORD *code);
IMPORT HRESULT WINAPI D3DXFindShaderComment(const DWORD *code, DWORD four, const void **data, DWORD *size);
IMPORT HRESULT WINAPI D3DXGetShaderSamplers(const DWORD *code, const char **names, DWORD *count);
IMPORT HRESULT WINAPI D3DXGetShaderInputSemantics(const DWORD *code, DWORD *semantics, DWORD *count);
IMPORT HRESULT WINAPI D3DXGetShaderOutputSemantics(const DWORD *code, DWORD *semantics, DWORD *count);

#define END 0x0000FFFFu
#define FOUR(a, b, c, d) ((DWORD)(a) | (DWORD)(b) << 8 | (DWORD)(c) << 16 | (DWORD)(d) << 24)
#define COMMENT(words) (0xFFFEu | (DWORD)(words) << 16)
/* 命令の語 (2.0 からは後ろの語の数を持つ)。 */
#define OP(code, len) ((DWORD)(code) | (DWORD)(len) << 24)
/* 引数の語: 種類と番号。 */
#define REG(kind, number) (0x80000000u | ((DWORD)(kind) & 7u) << 28 | ((DWORD)(kind) & 0x18u) << 8 | (DWORD)(number))
#define TO(kind, number) (REG(kind, number) | 0x000F0000u)
#define FROM(kind, number) (REG(kind, number) | 0x00E40000u)
/* dcl の初めの語: 使い方と番号。 */
#define USE(usage, index) (0x80000000u | (DWORD)(usage) | (DWORD)(index) << 16)
#define TEXTURE(kind) (0x80000000u | (DWORD)(kind) << 27)

static const DWORD VS11[] = {0xFFFE0101, OP(31, 0), USE(0, 0), TO(1, 0), OP(31, 0), USE(10, 1), TO(1, 3),
                             OP(1, 0), TO(4, 0), FROM(1, 0), OP(1, 0), TO(6, 0), FROM(1, 3), OP(1, 0), TO(5, 0), FROM(1, 3), END};
static const DWORD VS20[] = {0xFFFE0200, OP(31, 2), USE(0, 0), TO(1, 0), OP(31, 2), USE(5, 2), TO(1, 1),
                             OP(81, 5), TO(2, 0), END, 0, 0x3F800000, END,
                             OP(1, 2), TO(4, 0), FROM(1, 0), OP(1, 2), TO(6, 3), FROM(1, 1), OP(1, 2), TO(5, 1), FROM(1, 1),
                             OP(1, 2), TO(4, 2), FROM(1, 1), END};
static const DWORD VS30[] = {0xFFFE0300, OP(31, 2), USE(0, 0), TO(1, 0), OP(31, 2), USE(3, 0), TO(1, 1), OP(31, 2), USE(5, 3), TO(1, 2),
                             OP(31, 2), USE(0, 0), TO(6, 0), OP(31, 2), USE(5, 7), TO(6, 1), OP(31, 2), TEXTURE(2), TO(10, 1),
                             OP(31, 2), USE(10, 0), TO(6, 2), OP(1, 2), TO(6, 0), FROM(1, 0), END};
static const DWORD PS11[] = {0xFFFF0101, OP(81, 0), TO(2, 0), END, END, END, END, OP(66, 0), TO(3, 0), OP(1, 0), TO(0, 0), FROM(3, 0), END};
static const DWORD PS14[] = {0xFFFF0104, OP(81, 0), TO(2, 0), 0, 0, 0, 0, OP(66, 0), TO(0, 0), FROM(3, 0), END};
static const DWORD PS20[] = {0xFFFF0200, OP(31, 2), 0x80000000u, TO(3, 0), OP(31, 2), 0x80000000u, TO(1, 1),
                             OP(31, 2), TEXTURE(2), TO(10, 0), OP(31, 2), TEXTURE(3), TO(10, 4), OP(31, 2), 0x80000000u, TO(3, 5),
                             OP(1, 2), TO(8, 0), FROM(1, 1), OP(1, 2), TO(9, 0), FROM(1, 1), END};
static const DWORD PS30[] = {0xFFFF0300, OP(31, 2), USE(5, 1), TO(1, 0), OP(31, 2), USE(10, 2), TO(1, 1), OP(31, 2), USE(0, 0), TO(17, 0),
                             OP(31, 2), USE(0, 0), TO(17, 1), OP(31, 2), TEXTURE(4), TO(10, 2), OP(1, 2), TO(8, 1), FROM(1, 0), END};
static const DWORD NOTES[] = {0xFFFF0200, COMMENT(3), FOUR('A', 'B', 'C', 'D'), 0x11111111, 0x22222222, OP(1, 2), TO(8, 0), FROM(1, 0),
                              COMMENT(1), FOUR('E', 'F', 'G', 'H'), COMMENT(2), FOUR('A', 'B', 'C', 'D'), 0x33333333, COMMENT(0), END};
/* 注釈の長さが終わりを越える。 */
static const DWORD OVER[] = {0xFFFF0200, COMMENT(3), FOUR('A', 'B', 'C', 'D'), END, END};
static const DWORD ODD[] = {0x12345678, OP(1, 2), TO(8, 0), FROM(1, 0), END};
static const DWORD TX[] = {0x54580200, END};

/* 並びと番号の問い: 出力を番号の順でなく書く頂点シェーダー、色とテクスチャ座標の混じる画素シェーダー。 */
static const DWORD VS20B[] = {0xFFFE0200, OP(1, 2), TO(6, 5), FROM(1, 0), OP(1, 2), TO(5, 1), FROM(1, 0), OP(1, 2), TO(4, 2), FROM(1, 0),
                              OP(1, 2), TO(6, 1), FROM(1, 0), OP(1, 2), TO(4, 1), FROM(1, 0), OP(1, 2), TO(5, 0), FROM(1, 0),
                              OP(1, 2), TO(4, 0), FROM(1, 0), OP(1, 2), TO(6, 1), FROM(1, 0), END};
static const DWORD VS30B[] = {0xFFFE0300, OP(31, 2), USE(10, 1), TO(6, 3), OP(31, 2), USE(0, 0), TO(6, 0), OP(31, 2), USE(5, 0), TO(1, 3),
                              OP(31, 2), USE(0, 0), TO(1, 1), OP(1, 2), TO(6, 3), FROM(1, 1), END};
static const DWORD PS11B[] = {0xFFFF0101, OP(66, 0), TO(3, 3), OP(66, 0), TO(3, 1), OP(5, 0), TO(0, 1), FROM(1, 1), FROM(3, 3),
                              OP(5, 0), TO(0, 1), FROM(1, 0), FROM(3, 1), END};
static const DWORD PS14B[] = {0xFFFF0104, OP(66, 0), TO(0, 2), FROM(3, 4), OP(64, 0), TO(0, 1), FROM(3, 2), OP(1, 0), TO(0, 0), FROM(1, 1), END};
static const DWORD PS20B[] = {0xFFFF0200, OP(31, 2), USE(0, 2), TO(3, 5), OP(31, 2), USE(0, 1), TO(1, 1), OP(31, 2), USE(0, 0), TO(1, 0),
                              OP(31, 2), 0x80000000u, TO(3, 1), OP(1, 2), TO(9, 0), FROM(1, 0), OP(1, 2), TO(8, 2), FROM(1, 0),
                              OP(1, 2), TO(8, 0), FROM(1, 0), END};
static const DWORD NOTES2[] = {0xFFFF0200, COMMENT(1), FOUR('A', 'A', 'A', 'A'), OP(1, 2), TO(8, 0), FROM(1, 0),
                               COMMENT(2), FOUR('I', 'J', 'K', 'L'), 0x44444444, END};

/* 定数の表 (CTAB) の定数。 */
typedef struct {
    const char *name;
    WORD set, first, count;
} Constant;

static const Constant CONSTANTS[] = {{"tex", 3, 0, 1}, {"matrix", 2, 4, 4}, {"cube", 3, 4, 1}, {"pair", 3, 1, 2}, {"flag", 0, 0, 1}};
#define KINDS 5u

static DWORD tabled[96];
static const DWORD SENTINEL = 0xAAAAAAAAu;

static DWORD copy_text(BYTE *to, const char *text) {
    DWORD n = 0;
    do {
        to[n] = (BYTE)text[n];
    } while (text[n++] != 0);
    return (n + 3u) & ~3u;
}

/* 版 `version` の、定数の表を注釈に持つコードを組む。 */
static void table_up(DWORD version, DWORD kinds) {
    DWORD *head = tabled + 3;
    BYTE *body = (BYTE *)head;
    DWORD at = 28 + 20 * kinds;
    DWORD kind = 0;
    DWORD i;
    for (i = 0; i < 96; i++) {
        tabled[i] = 0;
    }
    for (i = 0; i < kinds; i++) {
        BYTE *info = body + 28 + 20 * i;
        DWORD *type;
        *(DWORD *)info = at;
        at += copy_text(body + at, CONSTANTS[i].name);
        *(WORD *)(info + 4) = CONSTANTS[i].set;
        *(WORD *)(info + 6) = CONSTANTS[i].first;
        *(WORD *)(info + 8) = CONSTANTS[i].count;
        *(DWORD *)(info + 12) = at;
        type = (DWORD *)(body + at);
        type[0] = CONSTANTS[i].set == 3 ? 4u | 12u << 16 : 2u | 3u << 16;
        type[1] = 4u | 4u << 16;
        type[2] = 1;
        type[3] = 0;
        at += 16;
    }
    head[0] = 28;
    head[1] = at;
    at += copy_text(body + at, "sake");
    head[2] = version;
    head[3] = kinds;
    head[4] = 28;
    head[5] = 0;
    head[6] = at;
    at += copy_text(body + at, "ps_3_0");
    kind = at / 4;
    tabled[0] = version;
    tabled[1] = COMMENT(kind + 1);
    tabled[2] = FOUR('C', 'T', 'A', 'B');
    tabled[3 + kind] = END;
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static DWORD offset(const DWORD *code, const void *at) {
    if (at == (const void *)SENTINEL) {
        return SENTINEL;
    }
    return at == NULL ? 0u : (DWORD)((const BYTE *)at - (const BYTE *)code);
}

static void sized(const char *name, const DWORD *code) {
    put(name);
    field(".size=", D3DXGetShaderSize(code));
    field(" version=", D3DXGetShaderVersion(code));
    put("\r\n");
}

static void found(const char *name, const DWORD *code, DWORD four, int with_data, int with_size) {
    const void *data = (const void *)SENTINEL;
    DWORD size = SENTINEL;
    HRESULT hr = D3DXFindShaderComment(code, four, with_data ? &data : NULL, with_size ? &size : NULL);
    put(name);
    field(".find=", (DWORD)hr);
    field(" data=", offset(code, data));
    field(" size=", size);
    put("\r\n");
}

static void sampled(const char *name, const DWORD *code, int with_names, int with_count) {
    const char *names[16];
    DWORD count = SENTINEL;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 16; i++) {
        names[i] = (const char *)SENTINEL;
    }
    hr = D3DXGetShaderSamplers(code, with_names ? names : NULL, with_count ? &count : NULL);
    put(name);
    field(".samplers=", (DWORD)hr);
    field(" count=", count);
    for (i = 0; i < 16; i++) {
        if (names[i] != (const char *)SENTINEL) {
            field(" at=", i);
            field(":", offset(code, names[i]));
            put(" ");
            put(names[i] == NULL ? "-" : names[i]);
        }
    }
    put("\r\n");
}

typedef HRESULT(WINAPI *SEMANTICS)(const DWORD *, DWORD *, DWORD *);

static void meant(const char *name, const char *side, SEMANTICS get, const DWORD *code) {
    DWORD pairs[32];
    DWORD count = SENTINEL;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 32; i++) {
        pairs[i] = SENTINEL;
    }
    hr = get(code, pairs, &count);
    put(name);
    put(side);
    field("=", (DWORD)hr);
    field(" count=", count);
    for (i = 0; i < 16; i++) {
        if (pairs[2 * i] != SENTINEL) {
            field(" ", pairs[2 * i]);
            field(",", pairs[2 * i + 1]);
        }
    }
    count = SENTINEL;
    hr = get(code, NULL, &count);
    field(" alone=", (DWORD)hr);
    field(",", count);
    put("\r\n");
}

static void looked(const char *name, const DWORD *code) {
    sized(name, code);
    meant(name, ".in", D3DXGetShaderInputSemantics, code);
    meant(name, ".out", D3DXGetShaderOutputSemantics, code);
    sampled(name, code, 1, 1);
}

static void null_size(void) { line("null.size", D3DXGetShaderSize(NULL)); }
static void null_version(void) { line("null.version", D3DXGetShaderVersion(NULL)); }
static void null_find(void) { found("null", NULL, FOUR('A', 'B', 'C', 'D'), 1, 1); }
static void null_samplers(void) { sampled("null", NULL, 1, 1); }
static void null_in(void) { meant("null", ".in", D3DXGetShaderInputSemantics, NULL); }
static void null_out(void) { meant("null", ".out", D3DXGetShaderOutputSemantics, NULL); }
static void no_count(void) {
    line("nocount.samplers", (DWORD)D3DXGetShaderSamplers(PS20, NULL, NULL));
    line("nocount.in", (DWORD)D3DXGetShaderInputSemantics(VS30, NULL, NULL));
}

static void tried(const char *name, void (*body)(void)) {
    if (escapes(body)) {
        put(name);
        line(".raised", raised);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dxshader: start\r\n");
    looked("vs11", VS11);
    looked("vs20", VS20);
    looked("vs30", VS30);
    looked("ps11", PS11);
    looked("ps14", PS14);
    looked("ps20", PS20);
    looked("ps30", PS30);
    looked("notes", NOTES);
    found("notes.abcd", NOTES, FOUR('A', 'B', 'C', 'D'), 1, 1);
    found("notes.efgh", NOTES, FOUR('E', 'F', 'G', 'H'), 1, 1);
    found("notes.none", NOTES, FOUR('N', 'O', 'N', 'E'), 1, 1);
    found("notes.nodata", NOTES, FOUR('A', 'B', 'C', 'D'), 0, 1);
    found("notes.nosize", NOTES, FOUR('A', 'B', 'C', 'D'), 1, 0);
    sized("over", OVER);
    found("over", OVER, FOUR('A', 'B', 'C', 'D'), 1, 1);
    sized("odd", ODD);
    found("odd", ODD, FOUR('A', 'B', 'C', 'D'), 1, 1);
    meant("odd", ".in", D3DXGetShaderInputSemantics, ODD);
    sized("tx", TX);
    table_up(0xFFFF0300, KINDS);
    looked("table.ps", tabled);
    found("table.ps", tabled, FOUR('C', 'T', 'A', 'B'), 1, 1);
    sampled("table.count", tabled, 0, 1);
    sampled("table.names", tabled, 1, 0);
    table_up(0xFFFE0300, KINDS);
    sampled("table.vs", tabled, 1, 1);
    table_up(0xFFFF0200, 0);
    sampled("table.empty", tabled, 1, 1);
    looked("vs20b", VS20B);
    looked("vs30b", VS30B);
    looked("ps11b", PS11B);
    looked("ps14b", PS14B);
    looked("ps20b", PS20B);
    found("notes2.aaaa", NOTES2, FOUR('A', 'A', 'A', 'A'), 1, 1);
    found("notes2.ijkl", NOTES2, FOUR('I', 'J', 'K', 'L'), 1, 1);
    found("tx", TX, FOUR('A', 'B', 'C', 'D'), 1, 1);
    meant("tx", ".in", D3DXGetShaderInputSemantics, TX);
    sampled("tx", TX, 1, 1);
    sampled("odd", ODD, 1, 1);
    meant("odd", ".out", D3DXGetShaderOutputSemantics, ODD);
    table_up(0x54580100, KINDS);
    sampled("table.tx", tabled, 1, 1);
    table_up(0xFFFF0101, KINDS);
    sampled("table.ps11", tabled, 1, 1);
    tried("null.size", null_size);
    tried("null.version", null_version);
    tried("null.find", null_find);
    tried("null.samplers", null_samplers);
    tried("null.in", null_in);
    tried("null.out", null_out);
    tried("nocount", no_count);
    put("d3dxshader: end\r\n");
    ExitProcess(42);
}

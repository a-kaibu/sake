/*
 * 定数の表 (CTAB の注釈) を手で組んでシェーダーのコードを作る。d3dxconst.c と d3dxset.c が使う。
 */
#ifndef D3DXCTAB_H
#define D3DXCTAB_H

typedef unsigned short WORD;
typedef unsigned char BYTE;

/* 表の組み立て。`body` は CTAB の後ろの本体で、位置は本体の先頭から。 */
static BYTE body[2048];
static DWORD used;
static DWORD code[640];

static DWORD text(const char *s) {
    DWORD at = used;
    while ((body[used++] = (BYTE)*s++) != 0) {
    }
    used = (used + 3u) & ~3u;
    return at;
}

static void word(DWORD at, DWORD value) {
    body[at] = (BYTE)value;
    body[at + 1] = (BYTE)(value >> 8);
    body[at + 2] = (BYTE)(value >> 16);
    body[at + 3] = (BYTE)(value >> 24);
}

static void half(DWORD at, DWORD value) {
    body[at] = (BYTE)value;
    body[at + 1] = (BYTE)(value >> 8);
}

static DWORD room(DWORD bytes) {
    DWORD at = used;
    used += bytes;
    return at;
}

/* D3DXSHADER_TYPEINFO。 */
static DWORD type(DWORD class, DWORD kind, DWORD rows, DWORD columns, DWORD elements, DWORD members, DWORD info) {
    DWORD at = room(16);
    half(at, class);
    half(at + 2, kind);
    half(at + 4, rows);
    half(at + 6, columns);
    half(at + 8, elements);
    half(at + 10, members);
    word(at + 12, info);
    return at;
}

typedef struct {
    const char *name;
    DWORD set, index, count, type, value;
} WANTED;

/* 表を組んで `code` に版 `version` のコードを作る。 */
static void build(DWORD version, const WANTED *constants, DWORD count) {
    DWORD creator, target, infos, i, words;
    creator = text("sake guest 1.0");
    target = text(version >= 0xFFFF0000u ? "ps_3_0" : "vs_3_0");
    infos = room(20 * count);
    for (i = 0; i < count; i++) {
        DWORD at = infos + 20 * i;
        word(at, text(constants[i].name));
        half(at + 4, constants[i].set);
        half(at + 6, constants[i].index);
        half(at + 8, constants[i].count);
        half(at + 10, 0);
        word(at + 12, constants[i].type);
        word(at + 16, constants[i].value);
    }
    word(0, 28);
    word(4, creator);
    word(8, version);
    word(12, count);
    word(16, infos);
    word(20, 0);
    word(24, target);
    words = used / 4;
    code[0] = version;
    code[1] = 0xFFFEu | (words + 1) << 16;
    code[2] = (DWORD)'C' | (DWORD)'T' << 8 | (DWORD)'A' << 16 | (DWORD)'B' << 24;
    for (i = 0; i < words; i++) {
        code[3 + i] = *(const DWORD *)(body + 4 * i);
    }
    code[3 + words] = 0x0000FFFFu;
}

/* 本体の先頭は見出し (28 バイト) に空ける。 */
static void clear(void) {
    DWORD i;
    for (i = 0; i < sizeof(body); i++) {
        body[i] = 0;
    }
    used = 28;
}

#define BOOL_SET 0
#define INT_SET 1
#define FLOAT_SET 2
#define SAMPLER_SET 3
#define SCALAR 0
#define VECTOR 1
#define ROW_MATRIX 2
#define COLUMN_MATRIX 3
#define OBJECT 4
#define STRUCT 5
#define TYPE_BOOL 1
#define TYPE_INT 2
#define TYPE_FLOAT 3
#define TYPE_SAMPLER2D 12
#define TYPE_VOID 0

#endif

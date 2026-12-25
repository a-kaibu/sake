/*
 * D3DDisassemble の、見出しの表を確かめる: 本物のシェーダーと、署名・要る機能・統計・割り当て・定数バッファを組み立てた入れ物。
 */
#include "d3dasm.h"
#include "win.h"
IMPORT DWORD WINAPI D3DReflect(const void *, DWORD, const void *, void **);

/* 組み立てている区画の印の位置と、入れ物の中の数。 */
static DWORD chunk;

static DWORD many_, flag_, code_, first_, held_, last_;
static void start(DWORD parts) {
    static const DWORD HEAD[] = {0x43425844, 0, 0, 0, 0, 1, 0};
    DWORD i;
    for (i = 0; i < COUNT_OF(HEAD); i++) {
        box[i] = HEAD[i];
    }
    box[7] = 0;
    used = 8 + parts;
}

static void part(DWORD tag) {
    box[8 + box[7]++] = used * 4;
    word(tag);
    chunk = used++;
}

static void close(void) {
    box[chunk] = (used - chunk - 1) * 4;
}

/* 開いている区画の中の、次に書く語の位置。 */
static DWORD here(void) {
    return (used - chunk - 1) * 4;
}

static DWORD letters(const char *text) {
    DWORD at = here(), size = length(text) + 1, i;
    unsigned char *bytes = (unsigned char *)(box + used);
    for (i = 0; i < (size + 3) / 4; i++) {
        word(0);
    }
    for (i = 0; i < size; i++) {
        bytes[i] = (unsigned char)text[i];
    }
    return at;
}

/* 署名の要素: 名前・番号・決まった意味・型・レジスタ・要素・流れ・精度。 */
typedef struct {
    const char *name;
    DWORD index, system, component, place, masks, stream, precision;
} Element;

enum { ISGN = 0x4E475349, OSGN = 0x4E47534F, PCSG = 0x47534350, ISG1 = 0x31475349, OSG1 = 0x3147534F, OSG5 = 0x3547534F, PSG1 = 0x31475350, SHEX = 0x58454853, STAT = 0x54415453, SFI0 = 0x30494653, RDEF = 0x46454452 };

static void signature(DWORD tag, const Element *elements, DWORD count) {
    DWORD last = tag >> 24, streamed = last == '1' || last == '5', precise = last == '1', first, i;
    part(tag);
    word(count);
    word(8);
    first = used;
    used += count * (6 + streamed + precise);
    for (i = 0; i < count; i++) {
        DWORD *at = box + first + i * (6 + streamed + precise);
        if (streamed) {
            *at++ = elements[i].stream;
        }
        at[0] = letters(elements[i].name);
        at[1] = elements[i].index;
        at[2] = elements[i].system;
        at[3] = elements[i].component;
        at[4] = elements[i].place;
        at[5] = elements[i].masks;
        if (precise) {
            at[6] = elements[i].precision;
        }
    }
    close();
}

static void code(DWORD version) {
    part(SHEX);
    word(version);
    word(2);
    close();
}

static void end(const char *name, DWORD flags) {
    box[6] = used * 4;
    seal(box);
    { static const DWORD IID[4] = {0x8d536ca1, 0x49560cca, 0x697837a8, 0x84557563}; void *r = NULL; put_hex(D3DReflect(box, box[6], IID, &r)); put("\n"); }
    show(name, box, box[6], flags, NULL);
}

static void signatures(void) {
    static const DWORD SYSTEMS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 63, 64, 65, 66, 67, 68, 69, 70, 71};
    static const char *const NAMES[] = {"SV_Target", "SV_Depth", "SV_Coverage", "SV_DepthGreaterEqual", "SV_DepthLessEqual", "SV_StencilRef", "SV_InnerCoverage", "SV_PrimitiveID", "sv_depth", "SV_OutputControlPointID", "a name of more than twenty letters", ""};
    static const DWORD TAGS[] = {ISGN, OSGN, PCSG, ISG1, OSG1, OSG5, PSG1};
    static const DWORD STAGES[] = {0x50, 0x10050, 0x40050};
    static Element elements[64];
    DWORD i, k, s;
    for (k = 0; k < COUNT_OF(TAGS); k++) {
        DWORD last = TAGS[k] >> 24, input = (TAGS[k] & 0xff) == 'I', output = (TAGS[k] & 0xff) == 'O';
        for (s = 0; s < COUNT_OF(STAGES); s++) {
            DWORD count = 0;
            for (i = 0; i < COUNT_OF(SYSTEMS); i++) {
                Element made = {"N", i * 1000, SYSTEMS[i], i % 5, i, (i & 15) | (i * 7 & 15) << 8, last == '5' ? i % 3 : 0, i % 7};
                elements[count++] = made;
            }
            for (i = 0; i < COUNT_OF(NAMES) * 2; i++) {
                Element made = {NAMES[i / 2], 0xffffffff, 0, 3, i % 2 == 0 ? 0xffffffff : 3, 0x50f, 0, 1};
                elements[count++] = made;
            }
            start(4);
            signature(TAGS[k], elements, count);
            if (!input) {
                signature(ISGN, NULL, 0);
            }
            if (!output) {
                signature(OSGN, NULL, 0);
            }
            code(STAGES[s]);
            end("signature", 0);
        }
    }
}

/* 語が一つずつ違う統計と、要る機能。 */
static void numbers(void) {
    static const DWORD SHOWN[] = {0, 28, 30, 31, 32, 33};
    DWORD i, k, w;
    for (i = 0; i < 6; i++) {
        for (k = 0; k < COUNT_OF(SHOWN); k++) {
            start(4);
            signature(ISGN, NULL, 0);
            signature(OSGN, NULL, 0);
            code(0x30050);
            part(STAT);
            for (w = 0; w < 37; w++) {
                word(w == SHOWN[k] || i == 5 ? i : 0);
            }
            close();
            end("statistics", 0x20);
        }
    }
    for (i = 0; i < 18; i++) {
        start(4);
        part(SFI0);
        word(i < 16 ? 1u << i : i == 16 ? 0xffffffff : 0x11);
        word(0);
        close();
        signature(ISGN, NULL, 0);
        signature(OSGN, NULL, 0);
        code(0x50);
        end("features", i == 17);
    }
}

/* 反映の情報の頭。表の位置は後から書く。 */
static DWORD sizes[8] = {0x31314452, 60, 24, 32, 40, 36, 12, 0};
static DWORD *resources(DWORD version, DWORD buffers, DWORD bindings) {
    DWORD *head = box + used + 2, i;
    static DWORD LONG[8]; static const DWORD UNUSED[] = {0x31314452, 60, 24, 32, 40, 36, 12, 0};
    for (i = 0; i < 8; i++) LONG[i] = sizes[i];
    part(RDEF);
    word(buffers);
    word(0);
    word(bindings);
    word(0);
    word(0xffff0000 | version);
    word(0);
    word(0);
    for (i = 0; i < COUNT_OF(LONG); i++) {
        word(LONG[i]);
    }
    head[6] = letters("a <guest>");
    return head;
}


static void bindings(DWORD version) {
    static const DWORD SAMPLES[] = {0, 1, 8, 0xffffffff};
    DWORD *head, first, i, count = many_, stride = version == 0x501 ? 10 : 8;
    start(4);
    signature(ISGN, NULL, 0);
    signature(OSGN, NULL, 0);
    code(code_);
    head = resources(version, 0, count);
    head[3] = here();
    first = used;
    used += count * stride;
    for (i = 0; i < count; i++) {
        DWORD *at = box + first + i * stride;
        at[0] = letters(i % 7 == 0 ? "a name of more than thirty letters" : "b");
        at[1] = i / 13;
        at[2] = (i * 5) % 11;
        at[3] = i % 13;
        at[4] = SAMPLES[i % 4];
        at[5] = i * i * i;
        at[6] = i % 5 == 0 ? 0 : i * i * 40;
        at[7] = i % 32;
        if (stride == 10) {
            at[8] = i % 3;
            at[9] = i;
        }
    }
    close();
    end("bindings", flag_);
}

/* 変数の型の例: 種類・要素の型・行・列・長さ。 */
static const struct {
    DWORD kind, base, rows, columns, elements;
} TYPES[] = {{0, 3, 1, 1, 0}, {1, 19, 1, 3, 2}, {2, 2, 2, 3, 1}, {3, 39, 4, 1, 100}, {4, 10, 0, 0, 0}, {7, 37, 0, 0, 3}, {6, 0, 1, 1, 0}, {8, 5, 1, 1, 0}, {0, 26, 1, 1, 0}, {1, 54, 1, 4, 0}};

/* 記録 `type` の型を書き、位置を返す。`members` があれば、名前・型・位置の 3 語ずつ。 */
static DWORD type(DWORD kind, DWORD base, DWORD size, DWORD elements, const DWORD *members, DWORD count) {
    DWORD at, list = 0, title = letters("Kind"), i;
    if (count != 0) {
        list = here();
        for (i = 0; i < count * 3; i++) {
            word(members[i]);
        }
    }
    at = here();
    word(kind | base << 16);
    word(size);
    word(elements | count << 16);
    word(list);
    for (i = 0; i < 4; i++) {
        word(0);
    }
    word(title);
    return at;
}

static void buffers(DWORD version) {
    DWORD kinds[COUNT_OF(TYPES) + 3], *head, table, first, count = COUNT_OF(TYPES), many = COUNT_OF(kinds), stride = version == 0x400 ? 6 : 10, label, initial, i, k;
    start(4);
    signature(ISGN, NULL, 0);
    signature(OSGN, NULL, 0);
    code(code_);
    head = resources(version, last_, 0);
    label = letters("v");
    initial = here();
    for (i = 0; i < 9; i++) {
        word(i * 0x11111111);
    }
    for (i = 0; i < count; i++) {
        kinds[i] = type(TYPES[i].kind, TYPES[i].base, TYPES[i].rows | TYPES[i].columns << 16, TYPES[i].elements, NULL, 0);
    }
    {
        DWORD inner[] = {label, kinds[0], 0, label, kinds[1], 16}, outer[] = {label, kinds[2], 0, label, 0, 32, label, 0, 64, label, kinds[0], 128};
        kinds[count] = type(5, 0, 1 | 4u << 16, 0, inner, 2);
        outer[4] = outer[7] = kinds[count];
        kinds[count + 1] = type(5, 0, 1 | 9u << 16, 3, outer, 4);
        outer[0] = label;
        outer[1] = kinds[count];
        kinds[count + 2] = type(5, 0, 1 | 9u << 16, 0, outer, 2);
    }
    head[1] = here();
    table = used;
    used += last_ * 6;
    first = here();
    for (k = 0; k < last_; k++) {
        DWORD held = k == 5 ? 0 : held_;
        DWORD at[6] = {0, held, here(), 64, 0, k};
        for (i = 0; i < held; i++) {
            word(label);
            word(i * i * i * 100);
            word(i * 4 % 40);
            word(i % 4);
            word(kinds[(i + k) % many]);
            word(i % 3 == 0 ? initial : 0);
            if (stride == 10) {
                word(0xffffffff);
                word(0);
                word(0xffffffff);
                word(0);
            }
        }
        at[0] = label;
        for (i = 0; i < 6; i++) {
            box[table + k * 6 + i] = at[i];
        }
    }
    (void)first;
    close();
    end("buffers", flag_);
}



IMPORT const char *WINAPI GetCommandLineA(void);
/* 表の間隔が sizes のとおりの、小さい RDEF。 */
static void small(DWORD version) {
    DWORD *head, a, b, c, d, i, k, stride, two[2], three;
    start(4); signature(ISGN, NULL, 0); signature(OSGN, NULL, 0); code(code_);
    head = resources(version, 2, 3);
    head[3] = here();
    stride = sizes[3] / 4; a = used; used += stride * 3;
    for (i = 0; i < 3; i++) { DWORD *at = box + a + i * stride; at[0] = letters(i == 0 ? "b0" : i == 1 ? "b1" : "b2"); at[1] = 0; at[5] = i; at[6] = 1; if (stride >= 10) { at[8] = i; at[9] = i + 5; } }
    two[0] = 0;
    /* 型: float と、それを二つ持つ構造体。 */
    for (i = 0; i < 1; i++) { k = letters("float"); c = here(); word(0 | 3 << 16); word(1 | 1 << 16); word(0); word(0); if (version >= 0x500) { for (d = 0; d < 4; d++) word(0); word(k); for (d = 36; d < sizes[5]; d += 4) word(0); } }
    a = letters("m0"); b = letters("m1"); k = letters("S");
    three = here(); word(a); word(c); word(0); for (d = 12; d < sizes[6]; d += 4) word(0); word(b); word(c); word(4); for (d = 12; d < sizes[6]; d += 4) word(0);
    d = here(); word(5); word(1 | 2 << 16); word(2 << 16); word(three); if (version >= 0x500) { word(0); word(0); word(0); word(0); word(k); }
    three = here(); i = sizes[4] / 4;
    a = used; used += i * 2; box[a] = letters("v0"); box[a + 1] = 0; box[a + 2] = 4; box[a + 3] = 2; box[a + 4] = c; box[a + i] = letters("v1"); box[a + i + 1] = 16; box[a + i + 2] = 8; box[a + i + 3] = 2; box[a + i + 4] = d;
    head[1] = here(); i = sizes[2] / 4; a = used; used += i * 2;
    box[a] = letters("c0"); box[a + 1] = 2; box[a + 2] = three; box[a + 3] = 32; box[a + i] = letters("c1"); box[a + i + 1] = 1; box[a + i + 2] = three; box[a + i + 3] = 16;
    close(); end("small", 0);
}
void entry(void) {
    static const DWORD NORMAL[8] = {0x31314452, 60, 24, 32, 40, 36, 12, 0};
    const char *t = GetCommandLineA(); DWORD i, n = 0, k, v;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*t != 0 && *t != ' ') t++;
    while (*t == ' ') t++;
    for (; *t >= '0' && *t <= '9'; t++) n = n * 10 + (DWORD)(*t - '0');
    code_ = 0x50;
    for (i = n < 900 ? 900 : n; i < 1000; i++) {
        char d[6];
        for (k = 0; k < 8; k++) sizes[k] = NORMAL[k];
        v = i < 300 ? 0x500 : i < 600 ? 0x501 : 0x400;
        k = i % 300;
        if (v == 0x501) sizes[3] = 40;
        if (i >= 900) {
            k = i - 900; if (k >= 72) break;
            v = k % 3 == 0 ? 0x400 : k % 3 == 1 ? 0x500 : 0x501; if (v == 0x501) sizes[3] = 40; flag_ = k / 3 % 2; last_ = k / 6 % 6 + 1; held_ = k < 36 ? 13 : 3;
        } else if (k == 0) {
        } else if (k < 100) { if (k % 10 >= 7) continue; if (k / 10 > 7) continue; { static const int BY[] = {4, 8, 16, 100, -4, -8, 1000}; sizes[k / 10] += (DWORD)BY[k % 10]; }
        } else if (k == 100) { sizes[3] = 40; code_ = 0x51; } else continue;
        if (i % 300 != 0 && i < 900 && k < 100 && k / 10 == 0 && v == 0x400 && 0) continue;
        d[0] = '#'; d[1] = (char)('0' + i / 100); d[2] = (char)('0' + i / 10 % 10); d[3] = (char)('0' + i % 10); d[4] = ' '; d[5] = 0; put(d);
        if (i >= 900) buffers(v); else small(v);
        code_ = 0x50;
    }
    ExitProcess(42);
}

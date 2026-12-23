/*
 * D3DDisassemble の、見出しの表を確かめる: 本物のシェーダーと、署名・要る機能・統計・割り当て・定数バッファを組み立てた入れ物。
 */
#include "d3dasm.h"
#include "win.h"
IMPORT DWORD WINAPI D3DReflect(const void *, DWORD, const void *, void **);

/* 組み立てている区画の印の位置と、入れ物の中の数。 */
static DWORD chunk;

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
static DWORD *resources(DWORD version, DWORD buffers, DWORD bindings) {
    DWORD *head = box + used + 2, i;
    static const DWORD LONG[] = {0x31314452, 60, 24, 32, 40, 36, 12, 0};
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

static DWORD many_, flag_, code_, first_, held_, last_;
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


static void tell(DWORD v, DWORD c, DWORD n, DWORD f) { put("@ "); put_hex(v); put(" "); put_hex(c); put(" "); put_hex(n); put(" "); put_hex(f); put(" "); put_hex(last_); put(" "); put_hex(held_); put("\n"); flag_ = f; code_ = c; many_ = n; }
void entry(void) {
    static const DWORD N[] = {1, 2, 10, 50, 100, 150, 169};
    DWORD i, f, v;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (f = 0; f < 2; f++) for (v = 0; v < 4; v++) for (i = 0; i < 7; i++) { tell(v & 1 ? 0x501 : 0x500, v & 2 ? 0x51 : 0x50, N[i], f); bindings(v & 1 ? 0x501 : 0x500); }
    for (f = 0; f < 2; f++) for (v = 0x400; v < 0x502; v += v == 0x500 ? 1 : 0x100) for (last_ = 1; last_ < 7; last_++) for (held_ = 1; held_ < 14; held_ += last_ == 1 ? 1 : 12) { tell(v, 0x50, 0, f); buffers(v); }
    ExitProcess(42);
}

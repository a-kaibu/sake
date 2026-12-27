/*
 * ID3DXFont の DrawTextA・DrawTextW。d3dxfont.c の偽の装置を使う。
 *
 * 渡したスプライトは呼ばれた方法と引数を書く偽の物で、字の並べ方が Draw の引数に出る。
 * 最後の場面はスプライトを渡さず、フォントが自分で作るスプライトが装置に呼ぶ方法を並べる。
 */
#define D3DXGLYPH
#include "d3dxfont.c"

typedef INT(WINAPI *DRAW_TEXT_A)(void *, void *, const char *, INT, DWORD *, DWORD, DWORD);
typedef INT(WINAPI *DRAW_TEXT_W)(void *, void *, const WCHAR *, INT, DWORD *, DWORD, DWORD);

static void floats(const char *what, const DWORD *values, DWORD count) {
    DWORD i;
    put(what);
    if (values == NULL) {
        put(" null");
    } else {
        for (i = 0; i < count; i++) {
            put(" ");
            put_hex(values[i]);
        }
    }
}

static HRESULT WINAPI sprite_query(void *self, const DWORD *id, void **object) {
    (void)self;
    words("sprite QueryInterface", id, 4);
    *object = NULL;
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI sprite_add_ref(void *self) {
    (void)self;
    put("sprite AddRef\r\n");
    return 2;
}

static DWORD WINAPI sprite_release(void *self) {
    (void)self;
    put("sprite Release\r\n");
    return 1;
}

static HRESULT WINAPI sprite_device(void *self, void **held) {
    (void)self;
    put("sprite GetDevice\r\n");
    *held = &device;
    return 0;
}

static HRESULT WINAPI sprite_get_transform(void *self, DWORD *matrix) {
    DWORD i;
    (void)self;
    put("sprite GetTransform\r\n");
    for (i = 0; i < 16; i++) {
        matrix[i] = i % 5 == 0 ? 0x3F800000u : 0;
    }
    return 0;
}

static HRESULT WINAPI sprite_set_transform(void *self, const DWORD *matrix) {
    (void)self;
    words("sprite SetTransform", matrix, 16);
    return 0;
}

static HRESULT WINAPI sprite_world_view(void *self, const DWORD *world, const DWORD *view) {
    (void)self;
    (void)world;
    (void)view;
    put("sprite SetWorldView\r\n");
    return 0;
}

static HRESULT WINAPI sprite_begin(void *self, DWORD flags) {
    (void)self;
    put("sprite Begin ");
    put_hex(flags);
    put("\r\n");
    return 0;
}

static HRESULT WINAPI sprite_draw(void *self, const Made *texture, const DWORD *source, const DWORD *center,
                                  const DWORD *position, DWORD color) {
    (void)self;
    put("sprite Draw ");
    put_hex(texture != NULL ? texture->number : 0);
    floats(" from", source, 4);
    floats(" center", center, 3);
    floats(" at", position, 3);
    put(" color ");
    put_hex(color);
    put("\r\n");
    return 0;
}

static HRESULT WINAPI sprite_flush(void *self) {
    (void)self;
    put("sprite Flush\r\n");
    return 0;
}

static HRESULT WINAPI sprite_end(void *self) {
    (void)self;
    put("sprite End\r\n");
    return 0;
}

static HRESULT WINAPI sprite_lost(void *self) {
    (void)self;
    put("sprite OnLostDevice\r\n");
    return 0;
}

static HRESULT WINAPI sprite_reset(void *self) {
    (void)self;
    put("sprite OnResetDevice\r\n");
    return 0;
}

static void *const sprite_table[14] = {(void *)sprite_query,         (void *)sprite_add_ref,
                                       (void *)sprite_release,       (void *)sprite_device,
                                       (void *)sprite_get_transform, (void *)sprite_set_transform,
                                       (void *)sprite_world_view,    (void *)sprite_world_view,
                                       (void *)sprite_begin,         (void *)sprite_draw,
                                       (void *)sprite_flush,         (void *)sprite_end,
                                       (void *)sprite_lost,          (void *)sprite_reset};
static void *const *const sprite_object = sprite_table;
#define FAKE ((void *)&sprite_object)

/* 描く矩形。幅と高さを 0 にすると矩形の端を調べる場面になる。 */
typedef struct {
    INT left, top, right, bottom;
} Box;

static const Box WIDE = {10, 20, 300, 200};
static const Box NARROW = {10, 20, 80, 200};
static const Box SMALL = {10, 20, 30, 30};

static void answered(const char *what, INT height, const DWORD *rect) {
    put(what);
    put(" = ");
    put_hex((DWORD)height);
    put("\r\n");
    if (rect != NULL) {
        words("rect", rect, 4);
    }
}

static void drawn(const char *what, void *sprite, const WCHAR *text, INT count, Box box, DWORD flags) {
    DWORD rect[4];
    rect[0] = (DWORD)box.left;
    rect[1] = (DWORD)box.top;
    rect[2] = (DWORD)box.right;
    rect[3] = (DWORD)box.bottom;
    answered(what, METHOD(font, 15, DRAW_TEXT_W)(font, sprite, text, count, rect, flags, 0x80FF4020u), rect);
}

static int created_font(INT height, const WCHAR *face) {
    made_count = 0;
    vertex_made = 0;
    block_made = 0;
    index_made = 0;
    font = NULL;
    said("Create", D3DXCreateFontW(&device, height, 0, 400, 1, 0, 1, 0, 0, 0, face, &font));
    return font != NULL;
}

/* 揃え、折り返し、タブ、切り取り、寸法だけの指定。 */
static void laid_out(void) {
    static const WCHAR plain[] = L"Ag i";
    static const WCHAR lines[] = L"To AV\r\nfi y\n\nz ";
    static const WCHAR words_text[] = L"one two  three four-five sixseveneightnineten x";
    static const WCHAR tabs[] = L"a\tbb\tccccccccc\td";
    static const WCHAR amps[] = L"a&b&&c&";
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    drawn("plain", FAKE, plain, -1, WIDE, 0);
    drawn("count 2", FAKE, plain, 2, WIDE, 0);
    drawn("count 0", FAKE, plain, 0, WIDE, 0);
    drawn("empty", FAKE, L"", -1, WIDE, 0);
    drawn("lines", FAKE, lines, -1, WIDE, 0);
    drawn("lines center vcenter", FAKE, lines, -1, WIDE, 0x1u | 0x4u);
    drawn("lines right bottom", FAKE, lines, -1, WIDE, 0x2u | 0x8u);
    drawn("single center vcenter", FAKE, lines, -1, WIDE, 0x1u | 0x4u | 0x20u);
    drawn("single right bottom", FAKE, lines, -1, WIDE, 0x2u | 0x8u | 0x20u);
    drawn("break", FAKE, words_text, -1, NARROW, 0x10u);
    drawn("break center", FAKE, words_text, -1, NARROW, 0x10u | 0x1u);
    drawn("break calc", NULL, words_text, -1, NARROW, 0x10u | 0x400u);
    drawn("tabs", FAKE, tabs, -1, WIDE, 0);
    drawn("tabs expanded", FAKE, tabs, -1, WIDE, 0x40u);
    drawn("tabs 4", FAKE, tabs, -1, WIDE, 0x40u | 0x80u | 0x400u);
    drawn("clipped", FAKE, lines, -1, SMALL, 0);
    drawn("clipped right", FAKE, lines, -1, SMALL, 0x2u | 0x8u);
    drawn("unclipped", FAKE, lines, -1, SMALL, 0x100u);
    drawn("calc", NULL, lines, -1, WIDE, 0x400u);
    drawn("calc center", NULL, lines, -1, WIDE, 0x400u | 0x1u | 0x4u);
    drawn("calc right bottom single", NULL, lines, -1, WIDE, 0x400u | 0x2u | 0x8u | 0x20u);
    drawn("calc empty", NULL, L"", -1, WIDE, 0x400u);
    drawn("prefix", FAKE, amps, -1, WIDE, 0);
    drawn("no prefix", FAKE, amps, -1, WIDE, 0x800u);
    answered("no rect", METHOD(font, 15, DRAW_TEXT_W)(font, FAKE, plain, -1, NULL, 0, 0xFFFFFFFFu), NULL);
    answered("no string", METHOD(font, 15, DRAW_TEXT_W)(font, FAKE, NULL, -1, NULL, 0, 0xFFFFFFFFu), NULL);
    plain_font("Release", 2);
}

/* カーニングのある書体と ANSI の呼び方。 */
static void proportional(void) {
    DWORD rect[4] = {0, 0, 400, 100};
    if (!created_font(-20, L"Verdana")) {
        return;
    }
    drawn("kerning", FAKE, L"To AV. fj", -1, WIDE, 0);
    answered("ansi", METHOD(font, 14, DRAW_TEXT_A)(font, FAKE, "Wy j", -1, rect, 0x1u, 0xFF000000u), rect);
    plain_font("Release", 2);
}

/* 改行、復帰、語の切れ目。字の数が分かる文字列で、行の幅と描く字を調べる。 */
static void broken(void) {
    static const WCHAR *const texts[] = {
        L"AB\nCD",     L"AB\r\nCD", L"AB\rCD",       L"ABC\r\n",    L"AB\n",
        L"AB \r\nCD", L"ABC\n\r",  L"ABC\r\r\nD",    L"A\tB\r\nC", L"ABC\r\nD\r\n"};
    static const WCHAR *const wrapped[] = {L"abcdefghijk",    L"abcd efgh",  L"ab cd  ef   ", L"abc\r\ndefgh ij",
                                           L"ab-cd-ef.gh,ij", L"a, (bc) de", L"   abcdefg"};
    static const Box FOUR = {10, 20, 42, 200};
    DWORD i;
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    for (i = 0; i < sizeof texts / sizeof *texts; i++) {
        drawn("calc", NULL, texts[i], -1, WIDE, 0x400u);
        drawn("drawn", FAKE, texts[i], -1, WIDE, 0);
    }
    for (i = 0; i < sizeof wrapped / sizeof *wrapped; i++) {
        drawn("calc wrapped", NULL, wrapped[i], -1, FOUR, 0x410u);
        drawn("wrapped", FAKE, wrapped[i], -1, FOUR, 0x10u);
    }
    plain_font("Release", 2);
}

/* 改行だけの行。本物は先頭の行がこうだと例外で落ちるので、出力の最後に置く。 */
static void blank_line(void) {
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    drawn("calc", NULL, L"AB\r\n\r\nCD", -1, WIDE, 0x400u);
    drawn("drawn", FAKE, L"AB\r\n\r\nCD", -1, WIDE, 0);
    plain_font("Release", 2);
}

/* スプライトを渡さない。 */
static void own_sprite(void) {
    if (!created_font(16, L"MS Gothic")) {
        return;
    }
    hidden = 1;
    drawn("own", NULL, L"Ag", -1, WIDE, 0);
    drawn("own again", NULL, L"g", -1, WIDE, 0);
    said("OnLostDevice", (HRESULT)METHOD(font, 16, PLAIN)(font));
    said("OnResetDevice", (HRESULT)METHOD(font, 17, PLAIN)(font));
    drawn("own after reset", NULL, L"A", -1, WIDE, 0);
    plain_font("Release", 2);
}

IMPORT BOOL WINAPI GetCharABCWidthsI(void *, UINT, UINT, WORD *, int *);
IMPORT DWORD WINAPI GetGlyphIndicesW(void *, const WCHAR *, int, WORD *, DWORD);

/* 一字ずつ描いてから GetGlyphData で聞き、字の番号の升を読み直すかと ABC を書く。読み直すなら LockRect が出る。 */
static void rasterized(void) {
    typedef HRESULT(WINAPI * PICK)(void *, UINT, void **, DWORD *, LONG *);
    static const WCHAR LETTERS[] = L"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,;:'\"!?()[]{}/\\|-_+*=<>&%$#@^~`";
    DWORD i;
    for (i = 0; LETTERS[i] != 0; i++) {
        WCHAR one[2];
        WORD index = 0;
        int abc[3] = {0, 0, 0};
        void *texture = NULL;
        DWORD box[4] = {0, 0, 0, 0};
        LONG cell[2] = {0, 0};
        void *dc;
        if (i % 24 == 0) {
            if (i != 0) {
                plain_font("Release", 2);
            }
            if (!created_font(-20, L"Verdana")) {
                return;
            }
        }
        one[0] = LETTERS[i];
        one[1] = 0;
        dc = ((void *(WINAPI *)(void *))(*(void ***)font)[8])(font);
        GetGlyphIndicesW(dc, one, 1, &index, 0);
        GetCharABCWidthsI(dc, index, 1, NULL, abc);
        put("letter ");
        put_hex(one[0]);
        put_hex(index);
        put_hex((DWORD)abc[0]);
        put_hex((DWORD)abc[1]);
        put_hex((DWORD)abc[2]);
        put("\r\n");
        drawn("one", FAKE, one, 1, WIDE, 0);
        put("pick\r\n");
        METHOD(font, 9, PICK)(font, index, &texture, box, cell);
        put("picked\r\n");
    }
    plain_font("Release", 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    page = 4;
    hidden = 1;
    laid_out();
    proportional();
    broken();
    own_sprite();
    rasterized();
    blank_line();
    put("d3dxdraw: end\r\n");
    ExitProcess(42);
}

/*
 * Direct2D の GDI の測り方の DrawText と、GDI に合わせたレイアウトの DrawTextLayout がウィンドウの描画先に描く画素のゲスト。
 *
 * MS Gothic の 13 画素の書式で、測り方 (classic と natural)、原点の端数、揃え、切り抜き、変換、DPI ごとに短い文字列を描く。
 */
#include "d2dpaint.h"

typedef struct {
    DWORD a;
    unsigned short b;
    unsigned short c;
    unsigned char d[8];
} Iid;

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const Iid *iid, void **factory);

typedef DWORD(WINAPI *Call2)(void *, DWORD);
typedef DWORD(WINAPI *Call4)(void *, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call5)(void *, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call6)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call7)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call8)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call9)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
#define AT(object, index, type) ((type)(*(void ***)(object))[index])

#define CREATE_TEXT_FORMAT 15
#define CREATE_TEXT_LAYOUT 18
#define CREATE_GDI_COMPATIBLE_TEXT_LAYOUT 19
#define SET_TEXT_ALIGNMENT 3
#define SET_UNDERLINE 36
#define SET_STRIKETHROUGH 37
#define OPTIONS_NONE 0u
#define OPTIONS_CLIP 2u
#define CLASSIC 1u
#define NATURAL_GDI 2u

static const Iid IID_DWRITE_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};

static void *writer;
static void *black;

static void *format(void) {
    void *made = NULL;
    line("format", AT(writer, CREATE_TEXT_FORMAT, Call8)(writer, (DWORD)L"MS Gothic", 0, 400, 0, 5, bits(13.0f), (DWORD)L"ja-jp", (DWORD)&made));
    return made;
}

static void text(const char *name, void *used, const unsigned short *words, DWORD length, float left, float top, DWORD options, DWORD measuring) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = left + 20.0f;
    place[3] = top + 14.0f;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT, Call7)(target, (DWORD)words, length, (DWORD)used, (DWORD)place, (DWORD)black, options, measuring);
    show(name, end(target));
}

/* アプリの作った GDI に合わせたレイアウトを DrawTextLayout で描く。 */
static void layout(const char *name, void *used, const unsigned short *words, DWORD length, float x, float y, DWORD natural) {
    void *made = NULL;
    line("layout", AT(writer, CREATE_GDI_COMPATIBLE_TEXT_LAYOUT, Call9)(writer, (DWORD)words, length, (DWORD)used, bits(20.0f), bits(16.0f), bits(1.0f), 0, natural, (DWORD)&made));
    AT(made, SET_UNDERLINE, Call4)(made, 1, 0, 1);
    AT(made, SET_STRIKETHROUGH, Call4)(made, 1, 1, 1);
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT_LAYOUT, Call5)(target, bits(x), bits(y), (DWORD)made, (DWORD)black, OPTIONS_NONE);
    show(name, end(target));
    release(made);
}

/* 理想の字幅のレイアウトの下線を、同じ端数の位置に描く。 */
static void ideal(const char *name, void *used, const unsigned short *words, DWORD length, float x, float y) {
    void *made = NULL;
    line("layout", AT(writer, CREATE_TEXT_LAYOUT, Call6)(writer, (DWORD)words, length, (DWORD)used, bits(20.0f), bits(16.0f), (DWORD)&made));
    AT(made, SET_UNDERLINE, Call4)(made, 1, 0, 1);
    AT(made, SET_STRIKETHROUGH, Call4)(made, 1, 1, 1);
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT_LAYOUT, Call5)(target, bits(x), bits(y), (DWORD)made, (DWORD)black, OPTIONS_NONE);
    show(name, end(target));
    release(made);
}

static void scenes(void) {
    void *plain = format();
    DWORD measuring;
    for (measuring = CLASSIC; measuring <= NATURAL_GDI; measuring++) {
        text("plain", plain, L"Ra", 2, 2.0f, 1.0f, OPTIONS_NONE, measuring);
        text("fraction", plain, L"Ra", 2, 2.4f, 1.6f, OPTIONS_NONE, measuring);
        text("narrow", plain, L"Ra go", 5, 2.0f, 0.0f, OPTIONS_CLIP, measuring);
        AT(plain, SET_TEXT_ALIGNMENT, Call2)(plain, 2);
        text("centered", plain, L"Ra", 2, 1.3f, 1.0f, OPTIONS_NONE, measuring);
        AT(plain, SET_TEXT_ALIGNMENT, Call2)(plain, 0);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.4f, 0.3f);
        text("moved", plain, L"Ra", 2, 2.0f, 1.0f, OPTIONS_NONE, measuring);
        transform(target, 1.25f, 0.0f, 0.0f, 1.25f, 0.0f, 0.0f);
        text("scaled", plain, L"Ra", 2, 1.0f, 0.0f, OPTIONS_NONE, measuring);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(120.0f), bits(120.0f));
        text("dots", plain, L"Ra", 2, 1.0f, 0.0f, OPTIONS_NONE, measuring);
        SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
    }
    layout("layout.classic", plain, L"Ra", 2, 2.0f, 1.0f, 0);
    layout("layout.natural", plain, L"Ra", 2, 2.3f, 1.7f, 1);
    ideal("layout.ideal", plain, L"Ra", 2, 2.3f, 1.7f);
    transform(target, 1.25f, 0.0f, 0.0f, 1.25f, 0.0f, 0.0f);
    layout("layout.scaled", plain, L"Ra", 2, 1.3f, 0.1f, 1);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    release(plain);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dgdilayout");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    scenes();
    release(black);
    release(writer);
    release(target);
    target_end("d2dgdilayout");
    ExitProcess(42);
}

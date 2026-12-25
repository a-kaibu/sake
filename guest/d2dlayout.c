/*
 * Direct2D の DrawText と DrawTextLayout がウィンドウの描画先に描く画素の縦断シナリオ。
 *
 * 24 x 16 画素のウィンドウの描画先へ、MS Gothic の 13 画素の書式で、揃え・折り返し・切り抜き・下線と取り消し線ごとに
 * 短い文字列を描き、EndDraw の後の画素を書く。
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
#define AT(object, index, type) ((type)(*(void ***)(object))[index])

#define CREATE_TEXT_FORMAT 15
#define CREATE_TEXT_LAYOUT 18
#define SET_TEXT_ALIGNMENT 3
#define SET_PARAGRAPH_ALIGNMENT 4
#define SET_WORD_WRAPPING 5
#define SET_UNDERLINE 36
#define SET_STRIKETHROUGH 37
#define OPTIONS_NONE 0u
#define OPTIONS_CLIP 2u

static const Iid IID_DWRITE_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};

static void *writer;
static void *black;

static void *format(void) {
    void *made = NULL;
    line("format", AT(writer, CREATE_TEXT_FORMAT, Call8)(writer, (DWORD)L"MS Gothic", 0, 400, 0, 5, bits(13.0f), (DWORD)L"ja-jp", (DWORD)&made));
    return made;
}

static void text(const char *name, void *used, const unsigned short *words, DWORD length, float left, float top, float right, float bottom, DWORD options) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT, Call7)(target, (DWORD)words, length, (DWORD)used, (DWORD)place, (DWORD)black, options, 0);
    show(name, end(target));
}

static void layout(const char *name, void *used, const unsigned short *words, DWORD length, float width, float x, float y, DWORD lines, DWORD options) {
    void *made = NULL;
    line("layout", AT(writer, CREATE_TEXT_LAYOUT, Call6)(writer, (DWORD)words, length, (DWORD)used, bits(width), bits(16.0f), (DWORD)&made));
    if (lines & 1) {
        AT(made, SET_UNDERLINE, Call4)(made, 1, 0, length);
    }
    if (lines & 2) {
        AT(made, SET_STRIKETHROUGH, Call4)(made, 1, 0, length);
    }
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT_LAYOUT, Call5)(target, bits(x), bits(y), (DWORD)made, (DWORD)black, options);
    show(name, end(target));
    release(made);
}

static void formats(void) {
    void *plain = format();
    DWORD i;
    text("plain", plain, L"Ra", 2, 2.0f, 1.0f, 22.0f, 15.0f, OPTIONS_NONE);
    text("fraction", plain, L"Ra", 2, 2.4f, 1.6f, 22.0f, 15.0f, OPTIONS_NONE);
    text("narrow", plain, L"Ra go", 5, 2.0f, 0.0f, 16.0f, 16.0f, OPTIONS_NONE);
    text("narrow.clip", plain, L"Ra go", 5, 2.0f, 2.0f, 16.0f, 9.0f, OPTIONS_CLIP);
    text("newline", plain, L"R\na", 3, 2.0f, 0.0f, 22.0f, 16.0f, OPTIONS_NONE);
    text("narrow.second", plain, L"Ra go", 5, 2.0f, -12.0f, 16.0f, 16.0f, OPTIONS_NONE);
    text("newline.second", plain, L"R\\na", 3, 2.0f, -12.0f, 22.0f, 16.0f, OPTIONS_NONE);
    text("empty", plain, L"", 0, 2.0f, 1.0f, 22.0f, 15.0f, OPTIONS_NONE);
    for (i = 1; i < 3; i++) {
        AT(plain, SET_TEXT_ALIGNMENT, Call2)(plain, i);
        text("aligned", plain, L"Ra", 2, 2.0f, 1.0f, 23.0f, 15.0f, OPTIONS_NONE);
    }
    AT(plain, SET_TEXT_ALIGNMENT, Call2)(plain, 0);
    for (i = 1; i < 3; i++) {
        AT(plain, SET_PARAGRAPH_ALIGNMENT, Call2)(plain, i);
        text("paragraph", plain, L"Ra", 2, 2.0f, 0.0f, 22.0f, 16.0f, OPTIONS_NONE);
    }
    AT(plain, SET_PARAGRAPH_ALIGNMENT, Call2)(plain, 0);
    layout("layout", plain, L"Ra", 2, 20.0f, 2.0f, 1.0f, 0, OPTIONS_NONE);
    layout("layout.fraction", plain, L"Ra", 2, 20.0f, 2.3f, 1.7f, 0, OPTIONS_NONE);
    layout("underline", plain, L"Ra", 2, 20.0f, 2.0f, 1.0f, 1, OPTIONS_NONE);
    layout("strikethrough", plain, L"Ra", 2, 20.0f, 2.0f, 1.0f, 2, OPTIONS_NONE);
    AT(plain, SET_WORD_WRAPPING, Call2)(plain, 1);
    text("unwrapped", plain, L"Ra go", 5, 2.0f, 0.0f, 16.0f, 16.0f, OPTIONS_NONE);
    text("unwrapped.clip", plain, L"Ra go", 5, 2.4f, 0.6f, 16.6f, 9.4f, OPTIONS_CLIP);
    layout("unwrapped.layout.clip", plain, L"Ra go", 5, 14.0f, 2.0f, 1.0f, 0, OPTIONS_CLIP);
    layout("underline.above", plain, L"Ra", 2, 20.0f, 2.3f, -3.0f, 1, OPTIONS_NONE);
    release(plain);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dlayout");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    formats();
    release(black);
    release(writer);
    release(target);
    target_end("d2dlayout");
    ExitProcess(42);
}

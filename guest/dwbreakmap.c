/*
 * 全ての文字の、行の折り返しと文字のまとまりの振る舞いの表。書体は MS ゴシック。
 *
 * - shape: 決まった並び (ラテン文字・仮名・括弧・数字・空白) の間に同じ文字を挟んだ文字列の、まとまりごとの長さと印
 *   (IDWriteTextLayout::GetClusterMetrics) の組。同じ組になる文字の範囲を次の行から並べる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

#define END 0x110000u
#define MOST 24u
typedef struct {
    DWORD count;
    DWORD words[MOST];
} Shape;
static Shape shapes[2048];
static unsigned short shape_of[END];
static DWORD shape_count;
static void *format;

static DWORD put_unit(WCHAR *units, DWORD at, DWORD character) {
    if (character < 0x10000u) {
        units[at] = (WCHAR)character;
        return at + 1;
    }
    units[at] = (WCHAR)(0xD800u + ((character - 0x10000u) >> 10));
    units[at + 1] = (WCHAR)(0xDC00u + (character & 0x3FFu));
    return at + 2;
}
static void measured(DWORD character, Shape *shape) {
    /* 0 は調べる文字。 */
    static const WCHAR PATTERN[] = {'a', 0, 0x3042, 0, '(', 0, ')', 0, '1', 0, ' ', 0, 0};
    static WCHAR units[32];
    static DWORD found[MOST][2];
    DWORD i, length = 0;
    void *layout = NULL;
    for (i = 0; i < COUNT(PATTERN); i++) {
        length = put_unit(units, length, PATTERN[i] == 0 ? character : PATTERN[i]);
    }
    shape->count = 0;
    SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, F_MAX, F_MAX, &layout);
    SLOT(layout, 62, ITEMSFN)(layout, found, MOST, &shape->count);
    for (i = 0; i < shape->count && i < MOST; i++) {
        shape->words[i] = found[i][1];
    }
    release(layout);
}
static BOOL same(const Shape *a, const Shape *b) {
    DWORD i;
    if (a->count != b->count) {
        return 0;
    }
    for (i = 0; i < a->count && i < MOST; i++) {
        if (a->words[i] != b->words[i]) {
            return 0;
        }
    }
    return 1;
}
static void shown(DWORD number) {
    DWORD first = END, on_line = 0, k;
    add_field("shape ", number);
    for (k = 0; k < shapes[number].count && k < MOST; k++) {
        add_field(" ", shapes[number].words[k] & 0xFFFFu);
        add("/");
        add_hex(shapes[number].words[k] >> 16, 2);
    }
    flush();
    for (k = 0; k <= END; k++) {
        BOOL now = k < END && shape_of[k] == number;
        if (now && first == END) {
            first = k;
        } else if (!now && first != END) {
            add(on_line == 0 ? " " : ",");
            add_hex(first, 4 + (first > 0xFFFFu) + (first > 0xFFFFFu));
            if (first != k - 1) {
                add("-");
                add_hex(k - 1, 4 + (k - 1 > 0xFFFFu) + (k - 1 > 0xFFFFFu));
            }
            first = END;
            if (++on_line == 16) {
                flush();
                on_line = 0;
            }
        }
    }
    if (on_line != 0) {
        flush();
    }
}

void entry(void) {
    DWORD character, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwbreakmap");
    format = gothic(0x41800000u);
    for (character = 0; character < END; character++) {
        /* 私用の面の中ほどは、初めと終わりの 0x400 文字だけを調べて間を埋める。 */
        if (character >= 0xF0400u && (character & 0xFFFFu) >= 0x400u && (character & 0xFFFFu) < 0xFC00u) {
            shape_of[character] = shape_of[character - 1];
            continue;
        }
        measured(character, &shapes[shape_count]);
        if (character > 0 && same(&shapes[shape_of[character - 1]], &shapes[shape_count])) {
            shape_of[character] = shape_of[character - 1];
            continue;
        }
        for (i = 0; !same(&shapes[i], &shapes[shape_count]); i++) {
        }
        shape_of[character] = (unsigned short)i;
        if (i == shape_count && shape_count < COUNT(shapes) - 1) {
            shape_count++;
        }
    }
    for (i = 0; i < shape_count; i++) {
        shown(i);
    }
    put("dwbreakmap: done\r\n");
    ExitProcess(42);
}

/*
 * 書体の代わりを探す決まりの表: 地域ごとに、もとの家族を渡さない MapCharacters が U+0020 から U+FFFF の一文字ずつに選ぶ書体。
 *
 * - <地域> <初め>-<終わり> <覆った長さ> <倍率> <書体>: 同じ答えの続く範囲。
 * - pair: 隣り合う範囲の境の二文字を渡したときに、一つめの書体が覆う長さが 2 になる境。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsource.h"

typedef struct {
    WCHAR name[64];
    DWORD words[4];
    DWORD covered;
    DWORD scale;
    DWORD hr;
} Answer;
static void *fallback;
static Answer now, last;

static void asked(DWORD units, Answer *answer) {
    void *font = NULL, *family = NULL, *names = NULL;
    static const DWORD SLOTS[] = {4, 5, 6, 10};
    DWORD i;
    for (i = 0; i < sizeof(Answer) / 2; i++) {
        ((volatile WCHAR *)answer)[i] = 0;
    }
    source_length = units;
    answer->hr = (DWORD)SLOT(fallback, 3, MAPFN)(fallback, (void *)&source, 0, units, NULL, NULL, 400, 0, 5, &answer->covered, &font, &answer->scale);
    if (font == NULL) {
        return;
    }
    for (i = 0; i < COUNT(SLOTS); i++) {
        answer->words[i] = SLOT(font, SLOTS[i], GETFN)(font);
    }
    SLOT(font, 3, OUTFN)(font, &family);
    SLOT(family, 6, OUTFN)(family, &names);
    SLOT(names, 8, TEXTFN)(names, 0, answer->name, COUNT(answer->name));
    release(names);
    release(family);
    release(font);
}
static void kept(Answer *to, const Answer *from) {
    DWORD i;
    for (i = 0; i < sizeof(Answer) / 2; i++) {
        ((volatile WCHAR *)to)[i] = ((const WCHAR *)from)[i];
    }
}
static BOOL same(const Answer *a, const Answer *b) {
    DWORD i;
    for (i = 0; i < sizeof(Answer) / 2; i++) {
        if (((const WCHAR *)a)[i] != ((const WCHAR *)b)[i]) {
            return 0;
        }
    }
    return 1;
}
static void shown(const WCHAR *locale, DWORD first, DWORD end) {
    DWORD i;
    add_wide(locale);
    add(" ");
    add_hex(first, 4);
    add("-");
    add_hex(end, 4);
    add_field(" ", last.covered);
    add(" ");
    add_hex(last.scale, 8);
    add(" \"");
    add_wide(last.name);
    add("\"");
    for (i = 0; i < 4; i++) {
        add("/");
        add_number(last.words[i]);
    }
    if (last.hr != 0) {
        add(" hr=");
        add_hex(last.hr, 8);
    }
    flush();
}

void entry(void) {
    static const WCHAR ENGLISH[] = {'e', 'n', '-', 'u', 's', 0};
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
    static const WCHAR *const LOCALES[] = {ENGLISH, JAPANESE};
    static WCHAR unit[2];
    DWORD i, k, first;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwfallmap");
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    source_text = unit;
    for (i = 0; i < COUNT(LOCALES); i++) {
        source_locale = LOCALES[i];
        first = 0x20;
        for (k = 0x20; k <= 0xFFFFu; k++) {
            unit[0] = (WCHAR)k;
            asked(1, &now);
            if (k == 0x20) {
                kept(&last, &now);
            } else if (!same(&now, &last)) {
                shown(LOCALES[i], first, k - 1);
                unit[0] = (WCHAR)(k - 1);
                unit[1] = (WCHAR)k;
                asked(2, &last);
                if (last.covered == 2) {
                    line("pair", k);
                }
                kept(&last, &now);
                first = k;
            }
        }
        shown(LOCALES[i], first, 0xFFFFu);
    }
    put("dwfallmap: done\r\n");
    ExitProcess(42);
}

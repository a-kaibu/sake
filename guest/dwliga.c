/*
 * DirectWrite の文字のレイアウトの、字の組み替え (合字と結合文字)。書体はメイリオと Meiryo UI と MS ゴシック。
 *
 * - <家族> <文字列>: まとまりと描く字。spaced は字の間隔を付けたもの。wrapped は幅 20 で折り返したもの。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static const WCHAR MEIRYO[] = {'M', 'e', 'i', 'r', 'y', 'o', 0};
static const WCHAR MEIRYO_UI[] = {'M', 'e', 'i', 'r', 'y', 'o', ' ', 'U', 'I', 0};
static const WCHAR L_OFFICE[] = {'o', 'f', 'f', 'i', 'c', 'e', ' ', 'f', 'i', 'f', 'l', ' ', 'f', 'f', 'l', ' ', 'f', 'f'};
static const WCHAR L_MARKS[] = {0x304B, 0x3099, 'e', 0x0301, 'a', 0x0308, 0x0301, 'q', 0x0301, 0x306F, 0x309A, 0x4E00, 0xFE00};
static const WCHAR L_KANA[] = {0x3042, 0x30FC, 0x2014, 0x2014, 0x2026, 0x2026, 'A', 'V', 'T', 'o', '1', '/', '2'};
static const WCHAR L_CONTROL[] = {'f', 0x200D, 'i', 'f', 0x200C, 'i', 'a', 0x0009, 0x0001, 0x007F, 0xFEFF, 'b'};
static const Sample LIGATURES[] = {SAMPLE("office", L_OFFICE), SAMPLE("marks", L_MARKS), SAMPLE("kana", L_KANA), SAMPLE("control", L_CONTROL)};

static void shown(const char *kind, const WCHAR *family, const Sample *sample, DWORD width, DWORD gap) {
    void *layout = laid(sample, width, 0x41800000u);
    SLOT(layout, 31, NAMEDFN)(layout, family, 0, sample->length);
    if (gap != 0) {
        SLOT(layout, 69, SPACEDFN)(layout, 0, gap, 0, 0, sample->length);
    }
    add_wide(family);
    add(" ");
    add(kind);
    add(" ");
    clusters(sample->name, layout);
    draw(sample->name, layout, 0, 0);
    metrics_and_lines(sample->name, layout);
    release(layout);
}
void entry(void) {
    static const WCHAR *const FAMILIES[] = {MEIRYO, MEIRYO_UI, GOTHIC};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwliga");
    for (i = 0; i < COUNT(FAMILIES); i++) {
        for (k = 0; k < COUNT(LIGATURES); k++) {
            shown("plain", FAMILIES[i], &LIGATURES[k], 0x43fa0000u, 0);
            shown("spaced", FAMILIES[i], &LIGATURES[k], 0x43fa0000u, F_ONE);
            shown("wrapped", FAMILIES[i], &LIGATURES[k], 0x41a00000u, 0);
        }
    }
    put("dwliga: done\r\n");
    ExitProcess(42);
}

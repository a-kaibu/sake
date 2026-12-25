/*
 * ゲストの作った源 (IWICBitmapSource) の上の切り抜きと向きの変換の測定: 形式と向きごとの、源への要求の順と答えと画素。
 * 源が画素を書く先は、呼んだ側の置き場の中ならその位置 (+n)、他の置き場なら temp と書く。
 */
#include "wicsource.h"

void entry(void) {
    static const DWORD kinds[] = {F_GRAY8, F_BGR24, F_BGRA, F_BGR565, F_BW, F_IDX4};
    static const WICRECT whole[] = {{0, 0, 13, 19}, {0, 0, 19, 13}};
    static const WICRECT part = {1, 2, 11, 16};
    DWORD i, j;
    void *made;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = 13;
    high = 19;
    for (i = 0; i < 6; i++) {
        format_at = kinds[i];
        for (j = 0; j < 8; j++) {
            refs = 1;
            put(formats[format_at].name);
            say(option_names[j]);
            made = turned(options[j], &hr);
            told("made", hr);
            refed();
            copied(made, NULL, 128, 4096);
            copied(made, &whole[options[j] & 1], 128, 4096);
            copied(made, &part, 64, 2048);
            freed(made);
        }
        refs = 1;
        put(formats[format_at].name);
        say("clip");
        made = clipped(&part, &hr);
        told("made", hr);
        refed();
        copied(made, NULL, 64, 2048);
        freed(made);
    }
    RELEASE(wic);
    ExitProcess(42);
}

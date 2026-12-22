/* 呼び元の画素を使う絵を貸し出して測るゲストが共に使う宣言。gdipbmp.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPLEND_H
#define SAKE_GUEST_GDIPLEND_H

#define STRIDE 128
#define ROWS 4
static PIXEL_BYTE given[STRIDE * ROWS];
static PIXEL_BYTE mine[STRIDE * ROWS + 64];

static inline void fill(PIXEL_BYTE *bytes, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        bytes[i] = (PIXEL_BYTE)next_random();
    }
}

/* 呼び元の画素を使う 12 × 4 の絵。 */
static inline GPOBJ lend(DWORD format) {
    GPOBJ image = NULL;
    fill(given, sizeof given);
    GdipCreateBitmapFromScan0(12, ROWS, STRIDE, format, given, &image);
    return image;
}

static inline void say_data(const BITMAPDATA *data) {
    say_words((const DWORD *)data, 4);
    if (data->scan0 >= given && data->scan0 < given + sizeof given) {
        say(" bitmap+");
        say_hex((DWORD)(data->scan0 - given));
    } else if (data->scan0 >= mine && data->scan0 < mine + sizeof mine) {
        say(" mine+");
        say_hex((DWORD)(data->scan0 - mine));
    } else {
        say(data->scan0 == NULL ? " null" : " other");
    }
}

#endif

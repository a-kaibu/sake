/* GDI+ の絵の多い画素を和で書くゲストが共に使う宣言。gdipbmp.h の後に取り込む。 */
#ifndef SAKE_GUEST_GDIPSUM_H
#define SAKE_GUEST_GDIPSUM_H

#define WIDE 256
#define TALL 256

/* 行ごとに 32 ビットずつ混ぜた和。どの並びでも 256 画素の行は 32 バイトの倍数。 */
static inline DWORD digest(const BITMAPDATA *data, DWORD bits) {
    DWORD hash = 0x811c9dc5u, y, x, count = (DWORD)data->width * bits / 32u;
    for (y = 0; y < (DWORD)data->height; y++) {
        const DWORD *row = (const DWORD *)(data->scan0 + (int)y * data->stride);
        for (x = 0; x < count; x += 8) {
            const DWORD *at = row + x;
            hash = (hash ^ at[0]) * 0x01000193u;
            hash = (hash ^ at[1]) * 0x01000193u;
            hash = (hash ^ at[2]) * 0x01000193u;
            hash = (hash ^ at[3]) * 0x01000193u;
            hash = (hash ^ at[4]) * 0x01000193u;
            hash = (hash ^ at[5]) * 0x01000193u;
            hash = (hash ^ at[6]) * 0x01000193u;
            hash = (hash ^ at[7]) * 0x01000193u;
        }
    }
    return hash;
}

static inline DWORD bits_of(DWORD format) {
    return format >> 8 & 255u;
}

static PIXEL_BYTE pixels[WIDE * TALL * 8];

static inline GPOBJ over_pixels(DWORD format, DWORD rows) {
    GPOBJ image = NULL;
    GdipCreateBitmapFromScan0(WIDE, (int)rows, (int)(WIDE * bits_of(format) / 8u), format, pixels, &image);
    return image;
}

/* 並び `format` の画素を `asked` で読む。 */
static inline void read_as(const char *name, DWORD format, DWORD asked, DWORD rows, DWORD shown) {
    GPOBJ image = over_pixels(format, rows);
    BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
    DWORD status = GdipBitmapLockBits(image, NULL, 1, asked, &data);
    say(name);
    say(" ");
    say_hex(format);
    say(" ");
    say_hex(asked);
    say("=");
    say_status(status);
    if (status == 0) {
        say(" ");
        say_hex(digest(&data, bits_of(asked)));
        say(" ");
        say_bytes(data.scan0, (shown * bits_of(asked) + 7u) / 8u);
        GdipBitmapUnlockBits(image, &data);
    }
    end_line();
    GdipDisposeImage(image);
}

#endif

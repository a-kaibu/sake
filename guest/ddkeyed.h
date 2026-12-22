/*
 * ビデオメモリの面の間の、キー付きの転送のキーの読み方。
 *
 * 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は測らない: 808 の表示装置 (RTX 2080 Ti) が障害を起こして止まり、面が失われる。
 */
#include "ddpix.h"

static const struct form RGB565 = IS_RGB565;
static const struct form RGB555 = IS_RGB555;
static const struct form A1RGB5 = IS_A1RGB5;
static const struct form RGB32 = IS_RGB32;
static const struct form ARGB32 = IS_ARGB32;

/* 形式の `channel` 番目の色のマスクと、その一番下のビット。 */
static DWORD low_bit(DWORD mask) {
    return mask & (0u - mask);
}

/*
 * 色 `channel` だけのキーを `as` の形式の全ての値にし、転送元の色 `channel` だけの全ての値のうち透けたものを書く。
 * 透けたものが無いキーは書かない。
 */
static void keyed(const struct form *from, const struct form *to, const struct form *as, DWORD channel) {
    DWORD in = from->format[2] / 8;
    DWORD bytes = to->format[2] / 8;
    DWORD mask = from->format[3 + channel];
    DWORD unit = low_bit(mask);
    DWORD count = mask / unit + 1;
    DWORD key_mask = as->format[3 + channel];
    DWORD key_unit = low_bit(key_mask);
    DWORD ends[8] = {0, 0, 0, 1, 0, 0, 0, 1};
    void *source = made(from, PLAIN | VIDEO, 256, 1);
    void *target = made(to, PLAIN | VIDEO, 256, 1);
    DWORD key;
    BYTE *pixels;
    DWORD i;
    put(from->name);
    put(" ");
    put(to->name);
    word("channel", channel);
    pixels = open_pixels(source);
    for (i = 0; i < count; i++) {
        store(pixels + i * in, in, i * unit | from->format[6]);
    }
    close_pixels(source);
    ends[2] = ends[6] = count;
    for (key = 0; key <= key_mask / key_unit; key++) {
        DWORD keys[2];
        DWORD first = 1;
        HRESULT hr;
        pixels = open_pixels(target);
        for (i = 0; i < count; i++) {
            store(pixels + i * bytes, bytes, 0x12481248u);
        }
        close_pixels(target);
        keys[0] = keys[1] = key * key_unit;
        ((CALL3)SLOT(source, 29))(source, (void *)8, keys);
        hr = ((BLT)SLOT(target, 5))(target, ends, source, ends + 4, 0x1008000, NULL);
        if (hr != 0) {
            word("hr", (DWORD)hr);
        }
        pixels = open_pixels(target);
        for (i = 0; i < count; i++) {
            if (load(pixels + i * bytes, bytes) == (bytes == 4 ? 0x12481248u : 0x1248u)) {
                if (first != 0) {
                    put(" ");
                    digits(key);
                    put(":");
                } else {
                    put(",");
                }
                first = 0;
                digits(i);
            }
        }
        close_pixels(target);
    }
    put("\r\n");
    release(target);
    release(source);
}

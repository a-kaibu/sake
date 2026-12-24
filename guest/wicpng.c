/*
 * WIC の PNG の読み方の測定: 圧縮した絵の途中が切れた・壊れたときに残る行、zlib の見出しの違い、パレット・透明色・解像度の塊の
 * 長さと順、IHDR の違い、大きさの上限を書く。ファイルは wicpng.h。
 */
#include "wicfile.h"
#include "wicpng.h"

#define ROW (BIG_WIDTH * 3)
static unsigned char work[sizeof big + 8192];
static __declspec(align(4)) unsigned char good[ROW * BIG_HEIGHT];
static __declspec(align(4)) unsigned char pixels[ROW * BIG_HEIGHT];

static void copy_bytes(unsigned char *to, const unsigned char *from, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        to[i] = from[i];
    }
}

static DWORD digest(const unsigned char *data, DWORD count) {
    DWORD hash = 2166136261u;
    const unsigned char *end = data + count;
    while (data != end) {
        hash = (hash ^ *data++) * 16777619u;
    }
    return hash;
}

/* 正しい絵と同じ行・0 の行・ほかの行の数と、最初のほかの行。 */
static void compare(void) {
    DWORD y, x, same = 0, zero = 0, other = 0, first = FILLED, last_same = FILLED;
    for (y = 0; y < BIG_HEIGHT; y++) {
        const DWORD *ours = (const DWORD *)(const void *)(pixels + y * ROW), *theirs = (const DWORD *)(const void *)(good + y * ROW);
        DWORD differ = 0, set = 0, s, z;
        /* 行は 4 バイトの倍数の長さ。 */
        for (x = 0; x < ROW / 4; x++) {
            differ |= ours[x] ^ theirs[x];
            set |= ours[x];
        }
        s = differ == 0;
        z = set == 0;
        if (s) {
            same++;
            last_same = y;
        } else if (z) {
            zero++;
        } else {
            other++;
            if (first == FILLED) {
                first = y;
            }
        }
    }
    put("  rows same=");
    put_hex(same);
    put(" last=");
    put_hex(last_same);
    put(" zero=");
    put_hex(zero);
    put(" other=");
    put_hex(other);
    put(" first=");
    put_hex(first);
    put(" digest=");
    put_hex(digest(pixels, sizeof pixels));
    put("\r\n");
}

static void picture(const char *name, DWORD size) {
    void *decoder, *frame = FILL;
    HRESULT hr, last = 0;
    DWORD y;
    WICRECT rect = {0, 0, BIG_WIDTH, 1};
    put(name);
    put("\r\n");
    decoder = decoder_of(work, size);
    if (decoder == NULL) {
        return;
    }
    hr = show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame));
    if (hr != 0) {
        RELEASE(decoder);
        return;
    }
    fill(pixels, 0xcc, sizeof pixels);
    show("  copy", CALL4(frame, COPY_PIXELS, NULL, ROW, sizeof pixels, pixels));
    compare();
    show("  again", CALL4(frame, COPY_PIXELS, NULL, ROW, sizeof pixels, pixels));
    compare();
    RELEASE(frame);
    RELEASE(decoder);
    /* 新しいデコーダーで、一行ずつ上から。 */
    decoder = decoder_of(work, size);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    fill(pixels, 0xcc, sizeof pixels);
    SetLastError(MARK);
    for (y = 0; y < BIG_HEIGHT; y++) {
        rect.y = (int)y;
        hr = CALL4(frame, COPY_PIXELS, &rect, ROW, ROW, pixels + y * ROW);
        if (y == 0 || hr != last) {
            line("  row", y);
            show("  copy", hr);
        }
        last = hr;
    }
    compare();
    RELEASE(frame);
    RELEASE(decoder);
    /* 新しいデコーダーで、終わりの行から。 */
    decoder = decoder_of(work, size);
    CALL2(decoder, DECODER_FRAME, 0, &frame);
    fill(pixels, 0xcc, sizeof pixels);
    SetLastError(MARK);
    for (y = BIG_HEIGHT; y-- > 0;) {
        rect.y = (int)y;
        hr = CALL4(frame, COPY_PIXELS, &rect, ROW, ROW, pixels + y * ROW);
        if (y == BIG_HEIGHT - 1 || hr != last) {
            line("  row", y);
            show("  copy", hr);
        }
        last = hr;
    }
    compare();
    RELEASE(frame);
    RELEASE(decoder);
    SetLastError(MARK);
}

static void fresh(void) {
    fill(work, 0, sizeof work);
    copy_bytes(work, big, sizeof big);
}

/* IDAT の長さを count にし、その後に IEND を置く。ファイルの長さを返す。 */
static DWORD shortened(DWORD count) {
    static const unsigned char end[16] = {0, 0, 0, 0, 0, 0, 0, 0, 'I', 'E', 'N', 'D', 0xae, 0x42, 0x60, 0x82};
    work[BIG_DATA + 2] = (unsigned char)(count >> 8);
    work[BIG_DATA + 3] = (unsigned char)count;
    copy_bytes(work + BIG_DATA + 8 + count, end, 16);
    return BIG_DATA + 8 + count + 16;
}

/* 中身の前に空の区画 (5 バイト) を blocks 個足し、最後の検査の数を壊す。count が 0 でなければ、終わりの count バイトを二つ目の塊に分ける。 */
static DWORD padded(DWORD blocks, DWORD count) {
    static const unsigned char empty[5] = {0, 0, 0, 0xff, 0xff};
    DWORD i, length = BIG_LENGTH + blocks * 5, size;
    unsigned char *data = work + BIG_DATA + 8;
    fresh();
    for (i = BIG_LENGTH; i-- > 2;) {
        data[i + blocks * 5] = big[BIG_DATA + 8 + i];
    }
    for (i = 0; i < blocks; i++) {
        copy_bytes(data + 2 + i * 5, empty, 5);
    }
    data[length - 1] ^= 1;
    size = shortened(length);
    if (count != 0) {
        unsigned char tail[16];
        copy_bytes(tail, data + length - count, count);
        shortened(length - count);
        data += length - count + 4;
        fill(data, 0, 4);
        data[3] = (unsigned char)count;
        data[4] = 'I';
        data[5] = 'D';
        data[6] = 'A';
        data[7] = 'T';
        copy_bytes(data + 8, tail, count);
        fill(data + 8 + count, 0, 4);
        copy_bytes(data + 12 + count, big + sizeof big - 12, 12);
        size += 12;
    }
    return size;
}

static void broken(void) {
    static const DWORD cuts[] = {0, 1, 2, 3, 40, 400, 3000, 8000, 12000, BIG_LENGTH - 60, BIG_LENGTH - 5, BIG_LENGTH - 4, BIG_LENGTH - 1};
    static const DWORD spots[] = {3, 10, 30, 60, 90, 200, 3000, 6000, 9000, 12000, BIG_LENGTH - 20, BIG_LENGTH - 6};
    static const DWORD pads[][2] = {{0, 1}, {0, 3}, {0, 4}, {0, 5}, {0, 6}, {0, 7}, {0, 12}, {698, 0}, {699, 0}, {700, 0}, {701, 0}, {1518, 0}, {1519, 0}, {1520, 0}};
    static const unsigned char heads[][2] = {{0x78, 0x9c}, {0x78, 0x00}, {0x79, 0x18}, {0x88, 0x1c}, {0x18, 0x19}, {0x08, 0x1d}, {0x78, 0xbb}, {0x58, 0x85}};
    unsigned char *data = work + BIG_DATA + 8;
    DWORD i;
    fresh();
    picture("whole", sizeof big);
    copy_bytes(good, pixels, sizeof good);
    for (i = 0; i < sizeof cuts / sizeof *cuts; i++) {
        fresh();
        line("cut", cuts[i]);
        picture("file", BIG_DATA + 8 + cuts[i]);
        picture("chunk", shortened(cuts[i]));
    }
    for (i = 0; i < sizeof spots / sizeof *spots; i++) {
        fresh();
        data[spots[i]] ^= 0x55;
        line("spot", spots[i]);
        picture("changed", sizeof big);
    }
    for (i = 0; i < sizeof heads / sizeof *heads; i++) {
        fresh();
        data[0] = heads[i][0];
        data[1] = heads[i][1];
        put_byte(data[0]);
        put_byte(data[1]);
        put(" ");
        picture("head", sizeof big);
    }
    for (i = 0; i < sizeof pads / sizeof *pads; i++) {
        line("pad", pads[i][0]);
        line("split", pads[i][1]);
        picture("padded", padded(pads[i][0], pads[i][1]));
    }
    fresh();
    data[2] |= 6;
    picture("block", sizeof big);
    fresh();
    data[BIG_LENGTH - 1] ^= 1;
    picture("adler", sizeof big);
}

static void whole_files(void) {
    DWORD i, at = 0;
    for (i = 0; i < sizeof files / sizeof *files; i++) {
        void *decoder, *frame = FILL;
        DWORD w, h, bits, frames = FILLED;
        put("file ");
        put(files[i].name);
        put("\r\n");
        decoder = decoder_of(small + at, files[i].size);
        at += files[i].size;
        if (decoder == NULL) {
            continue;
        }
        show("  count", CALL1(decoder, DECODER_COUNT, &frames));
        line("  frames", frames);
        if (show("  frame", CALL2(decoder, DECODER_FRAME, 0, &frame)) == 0) {
            outline(frame, &w, &h, &bits);
            colors_of(frame);
            corner(frame, w, h, bits);
            RELEASE(frame);
        }
        put(" decoder's\r\n");
        colors_at(decoder, DECODER_PALETTE);
        RELEASE(decoder);
        SetLastError(MARK);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    broken();
    whole_files();
    RELEASE(wic);
    ExitProcess(42);
}

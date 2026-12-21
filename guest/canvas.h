/*
 * 文字を描く先の面: 上から並ぶ 24 か 32 ビットの DIB を選んだ記憶の装置の文脈と、その画素の値の出し方。guest/textsys.c と
 * guest/textstrike.c が使う。
 */
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ obj);
IMPORT BOOL WINAPI GdiFlush(void);

/* 描く先の面: 上から並ぶ 24 か 32 ビットの DIB。 */
typedef struct {
    HDC dc;
    int width;
    int height;
    int bytes;
    int pitch;
    BYTE *bits;
} CANVAS;

static BITMAPINFO256 info;

static inline CANVAS canvas(int width, int height, int bits) {
    CANVAS c;
    c.width = width;
    c.height = height;
    c.bytes = bits / 8;
    c.pitch = (width * c.bytes + 3) & ~3;
    c.bits = NULL;
    c.dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = BI_RGB;
    SelectObject(c.dc, CreateDIBSection(NULL, &info, 0, (void **)&c.bits, NULL, 0));
    return c;
}

/* 面を 0 か、語ごとに変わる模様 (pattern) で埋める。 */
static inline void wash(const CANVAS *c, int pattern) {
    DWORD *word = (DWORD *)c->bits;
    DWORD *end = (DWORD *)(c->bits + c->pitch * c->height);
    DWORD value = 0;
    while (word < end) {
        *word++ = value;
        if (pattern) {
            value += 0x0D1F2B35u;
        }
    }
}

/* 面の全ての語の FNV-1a。 */
static inline DWORD digest(const CANVAS *c) {
    DWORD hash = 0x811C9DC5u;
    const DWORD *word = (const DWORD *)c->bits;
    const DWORD *end = (const DWORD *)(c->bits + c->pitch * c->height);
    GdiFlush();
    while (word < end) {
        hash = (hash ^ *word++) * 0x01000193u;
    }
    return hash;
}

/* 面の全ての画素 (一行ごと、0 のバイトは --)。 */
static inline void dump(const CANVAS *c) {
    static const char DIGITS[] = "0123456789ABCDEF";
    char pair[3];
    int x;
    int y;
    pair[2] = 0;
    GdiFlush();
    for (y = 0; y < c->height; y++) {
        for (x = 0; x < c->width * c->bytes; x++) {
            BYTE value = c->bits[y * c->pitch + x];
            pair[0] = DIGITS[value >> 4];
            pair[1] = DIGITS[value & 15];
            put(value == 0 ? "--" : pair);
        }
        put("\r\n");
    }
}

/*
 * 媒体の型 (AM_MEDIA_TYPE) の写しと、映像の復号器が描き手に出す形の並び。
 */

static const GUID MEDIATYPE_Video = MEDIA_ID(0x73646976);
static const GUID FORMAT_VideoInfo = {0x05589F80, 0xC356, 0x11CE, {0xBF, 0x01, 0x00, 0xAA, 0x00, 0x55, 0x59, 0x5A}};
static const GUID FORMAT_MPEGVideo = {0x05589F82, 0xC356, 0x11CE, {0xBF, 0x01, 0x00, 0xAA, 0x00, 0x55, 0x59, 0x5A}};
static const GUID FORMAT_VideoInfo2 = {0xF72A76A0, 0xEB0A, 0x11D0, {0xAC, 0xE4, 0x00, 0x00, 0xC0, 0xCC, 0x16, 0xBA}};

static void clear_media(MEDIA *type) {
    static const MEDIA NONE;
    *type = NONE;
}
/* 型 `from` を `to` へ写す。中身は新しい塊に写す。 */
static BOOL copy_media(MEDIA *to, const MEDIA *from) {
    *to = *from;
    to->data = NULL;
    if (from->length != 0) {
        to->data = CoTaskMemAlloc(from->length);
        if (to->data == NULL) { to->length = 0; return FALSE; }
        copy_bytes(to->data, from->data, from->length);
    }
    if (to->unknown != NULL) { ADDREF(to->unknown); }
    return TRUE;
}
static void free_media(MEDIA *type) {
    if (type->data != NULL) { CoTaskMemFree(type->data); type->data = NULL; type->length = 0; }
    if (type->unknown != NULL) { RELEASE(type->unknown); type->unknown = NULL; }
}
static MEDIA *new_media(const MEDIA *from) {
    MEDIA *type = CoTaskMemAlloc(sizeof *type);
    if (type != NULL && !copy_media(type, from)) { CoTaskMemFree(type); type = NULL; }
    return type;
}

/* VIDEOINFOHEADER2 は、頭と、追加の欄と、BITMAPINFOHEADER と、色の印か表の順。VIDEOINFOHEADER は追加を持たない。 */
typedef struct { DWORD size; LONG width, height; WORD planes, bits; DWORD compression, bytes; LONG across, down; DWORD used, important; } BITMAP;
typedef struct { LONG source[4], target[4]; DWORD bit_rate, errors; TIME period; } PICTURE_HEAD;
typedef struct { DWORD interlace, copying, aspect_x, aspect_y, control, reserved; } PICTURE_MORE; /* control は飛び越しと色の扱いの印 */

/* 復号器の出せる画素の並びの、数え上げる順。 */
typedef enum { PIXELS_YV12, PIXELS_Y41P, PIXELS_YUY2, PIXELS_UYVY, PIXELS_RGB24, PIXELS_RGB32, PIXELS_RGB565, PIXELS_RGB555, PIXELS_RGB8, PIXELS } PIXEL_KIND;
static const struct { GUID sub; WORD bits; DWORD compression; } PIXEL_KINDS[PIXELS] = {
    {MEDIA_ID(0x32315659), 12, 0x32315659}, {MEDIA_ID(0x50313459), 12, 0x50313459}, {MEDIA_ID(0x32595559), 16, 0x32595559}, {MEDIA_ID(0x59565955), 16, 0x59565955},
    {STREAM_ID(0xE436EB7D), 24, 0}, {STREAM_ID(0xE436EB7E), 32, 0}, {STREAM_ID(0xE436EB7B), 16, 3}, {STREAM_ID(0xE436EB7C), 16, 0},
    {STREAM_ID(0xE436EB7A), 8, 0},
};
/* 一つの並びを、扱いの印つきの VIDEOINFOHEADER2、印なしの VIDEOINFOHEADER2、VIDEOINFOHEADER の順に出す。 */
#define SHAPES 3u
#define OFFERS (PIXELS * SHAPES)
/* 描き手に試す形。数え上げる形の、YV12 の後から 256 色の前まで。 */
#define FIRST_TRIED (PIXELS_Y41P * SHAPES)
#define TRIED_END (PIXELS_RGB8 * SHAPES)
#define CONTROL 0x294D2181u

/* 続きを順に書き足す。書いた後の番地を返す。 */
static BYTE *append(BYTE *to, const void *from, DWORD size) {
    copy_bytes(to, from, size);
    return to + size;
}
/* `at` 番目の形。 */
static BOOL make_offer(const FACTS *facts, DWORD at, MEDIA *type) {
    static const DWORD MASKS[3] = {0xF800, 0x7E0, 0x1F};
    DWORD kind = at / SHAPES, shape = at % SHAPES, bits = PIXEL_KINDS[kind].bits, bytes = facts->width * facts->height * bits / 8;
    PICTURE_HEAD head = {{0, 0, (LONG)facts->width, (LONG)facts->height}, {0, 0, 0, 0}, 0, 0, facts->period};
    PICTURE_MORE more = {0, 0, facts->width * 2000, facts->height * 2000, shape == 0 ? CONTROL : 0, 0};
    BITMAP map = {sizeof map, (LONG)facts->width, (LONG)facts->height, 1, (WORD)bits, PIXEL_KINDS[kind].compression, bytes, 2000, 2000, 0, 0};
    const DWORD *colours = kind == PIXELS_RGB8 ? PALETTE : MASKS;
    DWORD colour_size = kind == PIXELS_RGB8 ? sizeof PALETTE : kind == PIXELS_RGB565 ? sizeof MASKS : 0, more_size = shape == 2 ? 0 : sizeof more;
    BYTE *end;
    map.used = kind == PIXELS_RGB8 ? COLOURS : 0;
    head.bit_rate = MpegBitRate(bytes, (DWORD)facts->period);
    clear_media(type);
    type->major = MEDIATYPE_Video;
    type->sub = PIXEL_KINDS[kind].sub;
    type->fixed = TRUE;
    type->size = bytes;
    type->format = shape == 2 ? FORMAT_VideoInfo : FORMAT_VideoInfo2;
    type->length = sizeof head + more_size + sizeof map + colour_size;
    type->data = CoTaskMemAlloc(type->length);
    if (type->data == NULL) { return FALSE; }
    end = append(append(append(type->data, &head, sizeof head), &more, more_size), &map, sizeof map);
    append(end, colours, colour_size);
    return TRUE;
}

/* 分け手の映像の出口が描き手に試す形: 組の中身のままの MPEG-1 の映像。 */
static const GUID MPEG_KINDS[] = {STREAM_ID(0xE436EB81), STREAM_ID(0xE436EB80)};
#define MPEG_OFFERS (sizeof MPEG_KINDS / sizeof MPEG_KINDS[0])
static BOOL make_mpeg_offer(const FACTS *facts, DWORD at, MEDIA *type) {
    PICTURE_HEAD head = {{0, 0, (LONG)facts->width, (LONG)facts->height}, {0, 0, 0, 0}, facts->bit_rate, 0, facts->period};
    BITMAP map = {sizeof map, (LONG)facts->width, (LONG)facts->height, 0, 0, 0, 0, 2000, 2000, 0, 0};
    DWORD size = facts->header_size <= HEADER_ROOM ? facts->header_size : HEADER_ROOM;
    BYTE *end;
    clear_media(type);
    type->major = MEDIATYPE_Video;
    type->sub = MPEG_KINDS[at];
    type->fixed = TRUE;
    type->size = 1;
    type->format = FORMAT_MPEGVideo;
    type->length = sizeof head + sizeof map + 2 * sizeof(DWORD) + size;
    type->data = CoTaskMemAlloc(type->length);
    if (type->data == NULL) { return FALSE; }
    end = append(append(type->data, &head, sizeof head), &map, sizeof map);
    end = append(append(end, &facts->time_code, sizeof(DWORD)), &size, sizeof(DWORD));
    append(end, facts->header, size);
    return TRUE;
}
/* 互換層が描ける並び: RGB24・RGB32・YUY2 (画素が Windows と同じことを確かめたもの)。 */
static BOOL drawable(DWORD at) { return at / SHAPES == PIXELS_YUY2 || at / SHAPES == PIXELS_RGB24 || at / SHAPES == PIXELS_RGB32; }
static DWORD picture_bits(DWORD at) { return PIXEL_KINDS[at / SHAPES].bits; }

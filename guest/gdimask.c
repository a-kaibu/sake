/*
 * GDI の MaskBlt の縦断シナリオ:
 * マスクの 1/0 で前景と背景のどちらの ROP が使われるか、ROP4 の並び、
 * モノクロマスクのビットの並び、ずらし位置、引数の検査を制御した画素で測る。
 */
#include "out.h"
#include "gdi.h"

extern void *memset(void *, int, unsigned long);
IMPORT long WINAPI GetBitmapBits(HBITMAP bmp, long bytes, void *bits);
IMPORT long WINAPI SetBitmapBits(HBITMAP bmp, DWORD bytes, const void *bits);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, unsigned int planes, unsigned int bits, const void *data);
IMPORT BOOL WINAPI MaskBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, HBITMAP mask, int mx, int my, DWORD rop);

static BITMAPINFO256 info;

static HBITMAP dib(LONG width, LONG height, WORD depth, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = depth;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    info.colors[0].blue = 0;
    info.colors[0].green = 0;
    info.colors[0].red = 0;
    info.colors[1].blue = 0xFF;
    info.colors[1].green = 0xFF;
    info.colors[1].red = 0xFF;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

void entry(void) {
    HDC dstdc;
    HDC srcdc;
    HBITMAP dstbmp;
    HBITMAP srcbmp;
    HBITMAP maskbmp;
    BYTE *dstbits = NULL;
    BYTE *srcbits = NULL;
    BYTE *maskbits = NULL;
    static BYTE maskmem[32];
    DWORD *dp;
    DWORD *sp;
    int x;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdimask: start\r\n");
    dstbmp = dib(16, 16, 32, &dstbits);
    srcbmp = dib(16, 16, 32, &srcbits);
    /* マスクはモノクロの DDB: 幅16 → 行 2 バイト (16 ビット揃え)、16 行で 32 バイト。
       中身は作る前に書く (CreateBitmap はその時点の中身を写す)。 */
    for (x = 0; x < 32; x++) {
        maskmem[x] = 0;
    }
    maskmem[0] = 0xAAu;   /* MSB 先なら device 行 0 で x 偶数が 1 */
    maskbits = maskmem;
    maskbmp = CreateBitmap(16, 16, 1, 1, maskmem);
    dstdc = CreateCompatibleDC(NULL);
    srcdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    SelectObject(srcdc, srcbmp);
    line("setup", dstbits != NULL && srcbits != NULL && maskbits != NULL);
    if (dstbits == NULL || srcbits == NULL || maskbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    sp = (DWORD *)srcbits;
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
        sp[x] = 0x99887766u;
    }
    /* device 行 0 (= メモリ行 15) に試験を並べる: 転送元は画素ごとに B=0x20+x で区別できる。 */
    for (x = 0; x < 8; x++) {
        sp[15 * 16 + x] = 0x00000020u + (DWORD)x;
    }
    /* マスクの device 行 0 (= メモリ行 15) の先頭バイトを 0xAA = 0b10101010 に。
       MSB 先なら x 偶数が 1。 */
    /* ROP4 0xAACC0020: byte3=0xAA (背景), byte2=0xCC (前景 SRCCOPY)。
       マスク 1 で前景なら写り、0 なら D 不変のはず。 */
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, maskbmp, 0, 0, 0xAACC0020u);
    line("basic", ret);
    for (x = 0; x < 8; x++) {
        put("px");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* ROP を反対に 0xCCAA0020: byte3=0xCC, byte2=0xAA。同じマスクで挙動が入れ替わるか。 */
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, maskbmp, 0, 0, 0xCCAA0020u);
    line("swapped", ret);
    for (x = 0; x < 8; x++) {
        put("sw");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* マスクのずらし: mx=1 でマスクの x+1 から読むか。 */
    for (x = 0; x < 16 * 16; x++) {
        dp[x] = 0x44332211u;
    }
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, maskbmp, 1, 0, 0xAACC0020u);
    line("offset", ret);
    for (x = 0; x < 8; x++) {
        put("of");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* 検査: 幅 0・負、マスク NULL、カラーのマスク */
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 0, 5, srcdc, 0, 0, maskbmp, 0, 0, 0xAACC0020u);
    line("zero.width", ret);
    ret = (DWORD)MaskBlt(dstdc, 0, 0, -3, 5, srcdc, 0, 0, maskbmp, 0, 0, 0xAACC0020u);
    line("neg.width", ret);
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, NULL, 0, 0, 0xAACC0020u);
    line("null.mask", ret);
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 1, srcdc, 0, 0, srcbmp, 0, 0, 0xAACC0020u);
    line("color.mask", ret);
    ret = (DWORD)MaskBlt(NULL, 0, 0, 8, 1, srcdc, 0, 0, maskbmp, 0, 0, 0xAACC0020u);
    line("null.dc", ret);
    /* 縮小と拡大 */
    ret = (DWORD)MaskBlt(dstdc, 0, 0, 8, 8, srcdc, 0, 0, maskbmp, 0, 0, 0xAACC0020u);
    line("enlarge", ret);
    put("gdimask: end\r\n");
    ExitProcess(42);
}

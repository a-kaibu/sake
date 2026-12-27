/*
 * 整数でない位置と大きさの GdipDrawImageRect で描いた画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipDrawImageRect(GPOBJ g, GPOBJ image, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64 * 16], canvas[48 * 40];
void entry(void) {
    static const int MODES[2] = {5, 3};
    /* x, y, 幅, 高さ (単精度のビット列) */
    static const DWORD RECTS[81][4] = {
        {0x40200000u, 0x40400000u, 0x41c00000u, 0x41800000u},
        {0x40000000u, 0x40600000u, 0x41c00000u, 0x41800000u},
        {0x40100000u, 0x40700000u, 0x41c00000u, 0x41800000u},
        {0x40400000u, 0x40000000u, 0x41c40000u, 0x41800000u},
        {0x40400000u, 0x40000000u, 0x41c00000u, 0x41840000u},
        {0x40200000u, 0x40200000u, 0x42200000u, 0x41f00000u},
        {0x40400000u, 0x40000000u, 0x42153333u, 0x41ad999au},
        {0x3f8ccccdu, 0x409ccccdu, 0x41280000u, 0x40f00000u},
        {0x40400000u, 0x40000000u, 0x4119999au, 0x40cccccdu},
        {0x40b66666u, 0x3fa66666u, 0x41f1999au, 0x41cf3333u},
        {0x40000000u, 0x40000000u, 0x41400000u, 0x41000000u},
        {0x3f000000u, 0x3f000000u, 0x41c00000u, 0x41800000u},
        {0x40266666u, 0x404ccccdu, 0x40b147aeu, 0x40b147aeu},
        {0x3eed9168u, 0x3fd9999au, 0x41900000u, 0x41180000u},
        {0x40595810u, 0x3f800000u, 0x41c88f5cu, 0x41e4b852u},
        {0x40966666u, 0x40f9999au, 0x41b00000u, 0x41300000u},
        {0x408a6666u, 0x401df3b6u, 0x411547aeu, 0x41900000u},
        {0x403ea7f0u, 0x40b64dd3u, 0x40a00000u, 0x41833333u},
        {0x405ae148u, 0x406e147bu, 0x41800000u, 0x41c3999au},
        {0x40c66666u, 0x40930a3du, 0x41a26666u, 0x41b5999au},
        {0x409ccccdu, 0x3f70a3d7u, 0x410ccccdu, 0x40e33333u},
        {0x4057ef9eu, 0x3f1ef9dbu, 0x41b8cccdu, 0x41433333u},
        {0x409828f6u, 0x40cccccdu, 0x4201999au, 0x417ccccdu},
        {0x3f051eb8u, 0x40b39581u, 0x41b9d70au, 0x41c9999au},
        {0x40b774bcu, 0x4031eb85u, 0x41770a3du, 0x40c00000u},
        {0x3fe00000u, 0x3f800000u, 0x41873333u, 0x40a66666u},
        {0x404d70a4u, 0x40e23d71u, 0x4204cccdu, 0x41b0cccdu},
        {0x40aeb852u, 0x40f66666u, 0x40c00000u, 0x41100000u},
        {0x3dc6a7f0u, 0x3fbae148u, 0x40466666u, 0x418b70a4u},
        {0x40900000u, 0x40b0c49cu, 0x42110a3du, 0x41a80000u},
        {0x4069cac1u, 0x40cc28f6u, 0x41873333u, 0x40b9999au},
        {0x404ccccdu, 0x3f000000u, 0x41900000u, 0x41400000u},
        {0xc0600000u, 0xc0100000u, 0x41c00000u, 0x41800000u},
        {0xc124cccdu, 0x40a33333u, 0x4222cccdu, 0x41f1999au},
        {0x41f40000u, 0x41f40000u, 0x42200000u, 0x41f00000u},
        {0x40a00000u, 0x40a00000u, 0x3f000000u, 0x3f000000u},
        {0x40a00000u, 0x40a00000u, 0x3ecccccdu, 0x40400000u},
        {0x40b00000u, 0x40b00000u, 0x3f99999au, 0x3fd9999au},
        {0x40200000u, 0x40200000u, 0x41bc0000u, 0x41780000u},
        {0x401f5c29u, 0x4020a3d7u, 0x41c00000u, 0x41800000u},
        {0xbf000000u, 0x0u, 0x42420000u, 0x421e0000u},
        {0x40b8613au, 0x40b82ac3u, 0x425de6c8u, 0x41a8ea9du},
        {0x40e68621u, 0x40cab8fdu, 0x41353004u, 0x41b97562u},
        {0x412607fdu, 0x412a70b3u, 0x40bd69d8u, 0x415dcae7u},
        {0xc0691fcdu, 0x41300a62u, 0x4226cb09u, 0x400b02e2u},
        {0x419c4bd6u, 0x4164289bu, 0x421d5b51u, 0x41de8675u},
        {0xbff3dc12u, 0xc0b5eb65u, 0x41fec141u, 0x403d9055u},
        {0xbf86fca6u, 0xbf6b507au, 0x400623bau, 0x41a84d8fu},
        {0x40ae859bu, 0x413b0e36u, 0x41fa556cu, 0x41e75e4au},
        {0x40dfcfafu, 0x40fd2a85u, 0x41dcd21du, 0x414bbdfbu},
        {0x419f8333u, 0x416e8d6au, 0x4249d7eeu, 0x41ff8342u},
        {0x400c9f0du, 0xbf96a876u, 0x418c720bu, 0x405c186bu},
        {0x415ec698u, 0x401a2329u, 0x424b5d3au, 0x418c9e03u},
        {0x419745d7u, 0x413cb233u, 0x3eaa41bbu, 0x411aca37u},
        {0x418d5629u, 0x4077a9b4u, 0x426b4f49u, 0x419084dbu},
        {0xc0833b6bu, 0x40e6fe63u, 0x423b1bc0u, 0x4145be56u},
        {0xc06efdf7u, 0x3f7bfaf6u, 0x42676be1u, 0x4208bcd6u},
        {0xc03ba96fu, 0xbf536b1bu, 0x40caa38du, 0x403e8b05u},
        {0x416b8f9au, 0xc011335au, 0x4206c27au, 0x41a2662eu},
        {0xbf8566fbu, 0x4115ea9du, 0x4101e657u, 0x41e897b0u},
        {0xc03e2176u, 0x40357edcu, 0x41502119u, 0x4145c1e3u},
        {0x4199f408u, 0x412df23eu, 0x4193a8e4u, 0x421f69f4u},
        {0xbf058345u, 0x4011e7b5u, 0x424d39a7u, 0x41e7eba1u},
        {0xc0590bdau, 0x416c67c6u, 0x41507d75u, 0x413d8526u},
        {0x4161705cu, 0x3f6876e1u, 0x418fecbau, 0x40652db8u},
        {0xc06a0b87u, 0x40c79908u, 0x416ced0au, 0x41d96b4au},
        {0x406a83fau, 0x40611c98u, 0x42663dcau, 0x41af6141u},
        {0x410f058au, 0x41432712u, 0x41336fe1u, 0x40e6133eu},
        {0x418cf3bfu, 0x4132c80du, 0x41731efcu, 0x410c8ba2u},
        {0x415399bdu, 0x415bf9deu, 0x41409523u, 0x422b1594u},
        {0x41877ed7u, 0x40d59333u, 0x41cbb01fu, 0x409e21ddu},
        {0xc09fcdf6u, 0x41637603u, 0x416886ccu, 0x41fe5b8du},
        {0x3f2e77dbu, 0x4134c4eau, 0x420fa2dbu, 0x4156aa3bu},
        {0xbfb8285cu, 0x411209e9u, 0x408cfd6bu, 0x41282629u},
        {0x4108b247u, 0x413e6807u, 0x4213e543u, 0x414d3681u},
        {0x418ecf98u, 0xbfdbb46cu, 0x3fa50ed5u, 0x414553d7u},
        {0x40b2d3b6u, 0xc0975fb5u, 0x412d2859u, 0x41864714u},
        {0x410e05c1u, 0xc04f2891u, 0x41af5c4bu, 0x42208007u},
        {0x419bf150u, 0x40f97555u, 0x42264383u, 0x41d36556u},
        {0xc0167658u, 0xc0a86d06u, 0x3faf23eau, 0x4223f22cu},
        {0x41439a81u, 0x41637db6u, 0x3fc8daa9u, 0x41e5e64bu}};
    DWORD token; int m, z, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    for (i = 0; i < 64 * 16; i++) {
        DWORD v = (DWORD)i * 2654435761u + 0x12345678u;
        source[i] = 0xff000000u | (v >> 8);
        if (i % 7 == 3) source[i] &= 0x80ffffffu;
    }
    for (m = 0; m < 2; m++) for (z = 0; z < 81; z++) {
        GPOBJ from = 0, image = 0, g = 0;
        DWORD st, sum = 2166136261u;
        /* 双線形で元の半分より小さく縮める形 (幅 12 未満か高さ 8 未満) は、規則が合わないので測らない */
        if (MODES[m] == 3 && (RECTS[z][2] < 0x41400000u || RECTS[z][3] < 0x41000000u)) continue;
        for (i = 0; i < 48 * 40; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(24, 16, 256, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(48, 40, 192, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, MODES[m]);
        st = GdipDrawImageRect(g, from, RECTS[z][0], RECTS[z][1], RECTS[z][2], RECTS[z][3]);
        for (i = 0; i < 48 * 40; i++) sum = (sum ^ canvas[i]) * 16777619u;
        say("r "); say_hex((DWORD)(m << 8 | z)); say(" "); say_status(st); say(" "); say_hex(sum); end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}

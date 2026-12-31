/* 補間した向きの二つの軸が等しい所で、立方体の読む面を測る Direct3D 8 のゲスト。四隅の一つの成分を 1 ulp ずつ動かして、一つの画素の面を読む。 */
#include "d3d8dev.h"

/* D3DFVF_XYZRHW | D3DFVF_TEX1 | D3DFVF_TEXCOORDSIZE3(0)。 */
#define DIRECTED 0x10104u


/* 面ごとに赤が、テクセルの位置で緑と青が違う色。小さい段では緑が段の番号で、青は市松。 */
static void fill(void *cube, DWORD edge, DWORD levels, int by_level) {
    DWORD locked[2];
    DWORD face, level, x, y;
    for (face = 0; face < 6; face++) {
        for (level = 0; level < levels; level++) {
            DWORD side = edge >> level;
            if (SLOT(CALL5, cube, CUBETEXTURE8_LOCK_RECT)(cube, face, level, (DWORD)locked, 0, 0) != 0) {
                line("lock", face);
                return;
            }
            for (y = 0; y < side; y++) {
                DWORD *row = (DWORD *)(locked[1] + y * locked[0]);
                for (x = 0; x < side; x++) {
                    DWORD green = by_level ? level * 50 : x * 32 + 5;
                    DWORD blue = by_level ? ((x ^ y) & 1) * 255 : y * 32 + 9;
                    row[x] = 0xFF000000u | ((face * 40 + 20) << 16) | (green << 8) | blue;
                }
            }
            SLOT(CALL2, cube, CUBETEXTURE8_UNLOCK_RECT)(cube, face, level);
        }
    }
}

/* 四隅の向きの語、読む画素の横と縦、動かす語の番号。 */
static const DWORD ties[26][15] = {
    {0xBF666666u, 0x3F333333u, 0x3F800000u, 0x3FA66666u, 0x3F19999Au, 0x3ECCCCCDu, 0xBF4CCCCDu, 0xBF333333u, 0x3F666666u, 0x3F8CCCCDu, 0xBF400000u, 0x3E99999Au, 8, 23, 10},
    {0xBF666666u, 0x3F333333u, 0x3F800000u, 0x3FA66666u, 0x3F19999Au, 0x3ECCCCCDu, 0xBF4CCCCDu, 0xBF333333u, 0x3F666666u, 0x3F8CCCCDu, 0xBF400000u, 0x3E99999Au, 8, 23, 11},
    {0x3F4207A9u, 0x3F1E8B66u, 0x3E83980Du, 0x3F233D2Au, 0x3F3849F0u, 0x3EA7D096u, 0x3F2F95C9u, 0x3F2266A8u, 0xBD861116u, 0x3F323E70u, 0x3F5206F9u, 0xBEB4969Du, 12, 6, 4},
    {0x3F7A9E6Du, 0x3D87FB6Du, 0x3F5A2D14u, 0x3F1FEF47u, 0xBEB87CFCu, 0x3F18167Fu, 0x3F303D21u, 0xBE964069u, 0x3F529A3Cu, 0x3F448514u, 0x3D685EB7u, 0x3F50F75Bu, 20, 5, 5},
    {0xBE7FB231u, 0x3F242725u, 0x3F541761u, 0x3D52EC0Au, 0x3F2393AFu, 0x3F2CCD75u, 0x3CCFE1BEu, 0x3F58FC91u, 0x3F4C6ECFu, 0x3EAD710Cu, 0x3F693030u, 0x3F494713u, 19, 7, 5},
    {0xBF3309F4u, 0x3F2C0214u, 0x3E653C87u, 0xBF21FB61u, 0x3F155349u, 0xBB80058Eu, 0xBF3CC59Cu, 0x3F478F85u, 0x3DB284BAu, 0xBF211884u, 0x3F4E059Du, 0xBE893B45u, 13, 11, 4},
    {0xBF792AB8u, 0x3EBD3E36u, 0x3F44C82Bu, 0xBF218C60u, 0x3E6CD371u, 0x3F4FF798u, 0xBF6D663Eu, 0xBDF577BDu, 0x3F3C6DB4u, 0xBF4C75A2u, 0xBEB0A27Bu, 0x3F6B33A5u, 12, 6, 5},
    {0xBEB3F326u, 0xBF4A25CEu, 0x3F5D9BF4u, 0x3EC9F8DBu, 0xBF616ECBu, 0x3F5BDDB2u, 0xBDBB1E8Au, 0xBF6DC3DDu, 0x3F5F7835u, 0xBCFB08A5u, 0xBF5E11EEu, 0x3F1BE913u, 4, 10, 8},
    {0x3F259732u, 0xBF1FA30Eu, 0x3E5BBC89u, 0x3F26D82Du, 0xBF32F4ADu, 0xBDB2AB02u, 0x3F72D567u, 0xBF66A2DCu, 0xBD2680B3u, 0x3F51DCD6u, 0xBF740EFAu, 0x3E82C6EBu, 7, 21, 7},
    {0x3F61EF5Eu, 0x3E15AFCEu, 0xBF7E9D3Eu, 0x3F408EA4u, 0xBEAACF39u, 0xBF4CC4FEu, 0x3F2917CCu, 0xBEC7DBE6u, 0xBF5D0838u, 0x3F6EB438u, 0xBE32A471u, 0xBF2C459Cu, 19, 10, 5},
    {0xBE1497E3u, 0x3F505795u, 0xBF580B78u, 0x3EB86967u, 0x3F267349u, 0xBF719510u, 0xBD0E11E2u, 0x3F5CAB27u, 0xBF3C2AF0u, 0x3E13ED58u, 0x3F72C9CEu, 0xBF7B12BAu, 6, 15, 8},
    {0xBF425CC2u, 0xBF41F538u, 0xBC722F22u, 0xBF429AF7u, 0xBF2D1E51u, 0x3EC68515u, 0xBF46B85Eu, 0xBF24DB4Eu, 0x3DA50813u, 0xBF24156Bu, 0xBF47BC1Du, 0x3CEFFBF7u, 19, 14, 10},
    {0xBF1C3617u, 0x3DBAE400u, 0xBF7321B3u, 0xBF28CFC3u, 0xBDFA0977u, 0xBF336E63u, 0xBF3EE3EDu, 0x3E8EECB0u, 0xBF262DD6u, 0xBF7F4B31u, 0xBC53E1E4u, 0xBF8A3BEEu, 13, 21, 11},
    {0xBE40B60Eu, 0xBF241063u, 0xBF515D74u, 0xBEC3570Au, 0xBF6E798Cu, 0xBF2A219Eu, 0xBE90C069u, 0xBF7AFB1Eu, 0xBF4FB18Du, 0x3CB837D1u, 0xBF51388Au, 0xBF1C5E81u, 4, 6, 2},
    {0x3F4EAF10u, 0x3F769B0Eu, 0xBDEC6D6Au, 0x3F3069FAu, 0x3F510E75u, 0x3B0D66D5u, 0x3F5AC58Bu, 0x3F2A9033u, 0x3E6C41B6u, 0x3F674091u, 0x3F2D953Cu, 0xBE557E5Eu, 4, 10, 7},
    {0x3F2E1254u, 0x3E3D3D0Cu, 0x3F4C0F95u, 0x3F7EEF77u, 0xBCB5ED72u, 0x3F635413u, 0x3F2D6DE3u, 0xBDFF2150u, 0x3F5790F5u, 0x3F6C65AAu, 0xBDF68C07u, 0x3F63A5F7u, 14, 9, 5},
    {0xBE787554u, 0x3F302CE3u, 0x3F30D43Au, 0x3EA3F75Fu, 0x3F2E8720u, 0x3F3A8EE3u, 0x3DFAA3A4u, 0x3F6FA91Du, 0x3F4AB2B5u, 0x3E038D40u, 0x3F6B7BC8u, 0x3F224804u, 13, 4, 5},
    {0xBF4A8CF1u, 0x3F2BE171u, 0x3E6CDC18u, 0xBF3BA657u, 0x3F3D6E90u, 0x3EC130DAu, 0xBF422245u, 0x3F42B3B7u, 0x3EB70210u, 0xBF63D1C3u, 0x3F2B0225u, 0xBE98C3DDu, 14, 8, 4},
    {0xBF7641C1u, 0xBE90ED50u, 0x3F6C2F91u, 0xBF6E3C14u, 0x3E00D58Du, 0x3F7DFBBBu, 0xBF3D7B53u, 0xBE972626u, 0x3F2989EBu, 0xBF1B0EF8u, 0x3DF53A1Bu, 0x3F7D04E7u, 6, 20, 8},
    {0x3E8597DBu, 0xBF4605A7u, 0x3F72DDD1u, 0xBE299A0Au, 0xBF2F35F3u, 0x3F25C37Cu, 0xBE4520DCu, 0xBF323B32u, 0x3F55A6B3u, 0x3EA7F168u, 0xBF4481C3u, 0x3F27059Eu, 18, 6, 5},
    {0x3F5D6FFBu, 0xBF6D0F92u, 0x3C5BB009u, 0x3F6E4C92u, 0xBF738645u, 0xBE973D47u, 0x3F2925E6u, 0xBF2F3E41u, 0x3E98B380u, 0x3F691D3Eu, 0xBF57EA7Fu, 0x3E622191u, 13, 16, 7},
    {0x3F28187Cu, 0xBE9B8297u, 0xBED06BDCu, 0x3F1FEC7Au, 0x3CC95E45u, 0xBF5F7882u, 0x3F4B01B5u, 0x3E9CF859u, 0xBF691CD2u, 0x3F1F6B2Bu, 0xBEBB83EDu, 0xBF2D3093u, 6, 7, 2},
    {0x3EA16329u, 0x3F47E71Fu, 0xBF1C7416u, 0x3EC1E36Cu, 0x3F2016C7u, 0xBF3AF15Eu, 0xBE368794u, 0x3F57AB23u, 0xBF4FAF57u, 0x3BCB35D9u, 0x3F4DA29Cu, 0xBF6C461Du, 5, 18, 8},
    {0xBF735B74u, 0xBF7A144Cu, 0xBE44F126u, 0xBF52E4EBu, 0xBF7A30C8u, 0x3E8B4390u, 0xBF27A47Fu, 0xBF13FD1Du, 0xBD3DAADEu, 0xBF21075Au, 0xBF323DCDu, 0xBEAED988u, 9, 18, 7},
    {0xBF75749Cu, 0x3E310BA0u, 0xBF296A53u, 0xBF5D35D4u, 0x3E9CCEEFu, 0xBF981020u, 0xBF7CAD35u, 0x3EB9587Fu, 0xBF3015F7u, 0xBF4261AAu, 0x3EC8A6BFu, 0xBF4B7ED9u, 11, 5, 5},
    {0xBD9D991Du, 0xBF61ED73u, 0xBF7F649Eu, 0xBEA7098Eu, 0xBF44BD1Cu, 0xBF3149E6u, 0xBD076D79u, 0xBF3F12D3u, 0xBF3C3589u, 0x3C648251u, 0xBF619A4Bu, 0xBF40F4F6u, 9, 7, 5},
};

/* 動かす幅。 */
#define REACH 40

/* 四隅の向き `corners` で四角を描き、画素 (`x`, `y`) の面の番号を返す。 */
static DWORD face_at(const DWORD *corners, DWORD x, DWORD y) {
    const float low = -0.5f;
    const float high = (float)SIDE - 0.5f;
    DWORD list[4 * 7];
    DWORD locked[2] = {0, 0};
    DWORD i, k, red;
    for (i = 0; i < 4; i++) {
        list[7 * i] = bits((i & 1) ? high : low);
        list[7 * i + 1] = bits((i & 2) ? high : low);
        list[7 * i + 2] = bits(0.5f);
        list[7 * i + 3] = ONE;
        for (k = 0; k < 3; k++) {
            list[7 * i + 4 + k] = corners[3 * i + k];
        }
    }
    call0(DEVICE8_BEGIN_SCENE);
    draw_up(5, 2, list, 7);
    call0(DEVICE8_END_SCENE);
    SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10);
    red = ((const DWORD *)(locked[1] + y * locked[0]))[x] >> 16 & 0xFF;
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    return (red - 20) / 40;
}

void entry(void) {
    void *cube = 0;
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8cubetie");
    line("aim", aim(21, NULL));
    render(7, 0);
    render(22, 1);
    render(137, 0);
    stage(0, 1, 2);
    stage(0, 2, 2);
    line("cube", SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, 0, 21, 1, (DWORD)&cube));
    fill(cube, 8, 1, 0);
    call2(DEVICE8_SET_TEXTURE, 0, (DWORD)cube);
    call1(DEVICE8_SET_VERTEX_SHADER, DIRECTED);
    for (i = 0; i < COUNT(ties); i++) {
        DWORD got[1 + (2 * REACH + 1 + 7) / 8];
        DWORD corners[12];
        d3d_fill(got, COUNT(got), 0);
        got[0] = i;
        for (k = 0; k < 12; k++) {
            corners[k] = ties[i][k];
        }
        for (k = 0; k <= 2 * REACH; k++) {
            corners[ties[i][14]] = ties[i][ties[i][14]] + k - REACH;
            got[1 + k / 8] |= face_at(corners, ties[i][12], ties[i][13]) << (4 * (k % 8));
        }
        d3d_words("tie", 0, got, COUNT(got));
    }
    put("d3d8cubetie: end\r\n");
    ExitProcess(42);
}

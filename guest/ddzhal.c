/*
 * Direct3D 7 の HAL の装置 (HAL と T&L HAL) の深度の形式ごとの深度テストとステンシル、深度の値の換算。
 *
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。描画先と深度の面だけを作り、面の間の転送はしない。
 */
#include "ddzdraw.h"

static const GUID GUID_HAL = {0x84e63de0u, 0x46aa, 0x11cf, {0x81, 0x6f, 0x00, 0x00, 0xc0, 0x20, 0x15, 0x6e}};

/* 左上と左下が深度 0.5、右上が深度 2.5 の、面全体を覆う赤の三角形。 */
static void slope(void *device) {
    static VERTEX v[3];
    DWORD i;
    v[0].x = 0xc1800000u;
    v[0].y = 0xc1800000u;
    v[1].x = 0x42800000u;
    v[1].y = 0xc1800000u;
    v[2].x = 0xc1800000u;
    v[2].y = 0x42800000u;
    for (i = 0; i < 3; i++) {
        v[i].z = i == 1 ? 0x40200000u : HALF_F;
        v[i].rhw = ONE_F;
        v[i].color = 0xffff0000u;
    }
    ((CALL1)SLOT(device, 5))(device);
    ((DRAW)SLOT(device, 25))(device, 4, 0x44u, v, 3, 0);
    ((CALL1)SLOT(device, 6))(device);
}

/* 深度 0・1 の間のいくつかの値を、Clear と描画が深度の面に書く値。 */
static void sweep(DD *dd, void *d3d, const DDPIXELFORMAT *format) {
    /* 0.1・0.2・0.25・0.7・0.75・0.9・1 の手前・2^-16・2^-24。 */
    static const DWORD DEPTHS[] = {0x3dcccccdu, 0x3e4ccccdu, 0x3e800000u, 0x3f333333u, 0x3f400000u, 0x3f666666u, 0x3f7fffffu, 0x37800000u, 0x33800000u};
    SURFACE *target = make(dd, 0x6040u, NULL);
    SURFACE *depth = make(dd, 0x24000u, format);
    void *device = NULL;
    HRESULT hr;
    DWORD i;
    if (target == NULL || depth == NULL) {
        return;
    }
    target->vtbl->add_attached_surface(target, depth);
    if (((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_HAL, target, &device) == 0) {
        state(device, D3DRENDERSTATE_CULLMODE, 1);
        state(device, D3DRENDERSTATE_ZENABLE, 1);
        state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
        put("  sweep");
        word("bits", format->bit_count);
        word("zmask", format->green_mask);
        for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
            clear(device, 3, 0, DEPTHS[i], 0);
            word("c", peek(depth, 3, 3, &hr));
            clear(device, 3, 0, ONE_F, 0);
            draw(device, DEPTHS[i], 0xffffffffu);
            word("d", peek(depth, 3, 3, &hr));
        }
        put("\r\n");
        ((CALL1)SLOT(device, 2))(device);
    }
    target->vtbl->delete_attached_surface(target, 0, depth);
    depth->vtbl->release(depth);
    target->vtbl->release(target);
}

/*
 * 深度 1 の頂点が色を書くか (深度のテストがあるときと無いとき) と、深度が右へ増えて x=4 で 1 に届く三角形の x=2 から 6 の画素の色。
 */
static void beyond(DD *dd, void *d3d, const DDPIXELFORMAT *format) {
    SURFACE *target = make(dd, 0x6040u, NULL);
    SURFACE *depth = make(dd, 0x24000u, format);
    void *device = NULL;
    HRESULT hr;
    DWORD i;
    if (target == NULL || depth == NULL) {
        return;
    }
    target->vtbl->add_attached_surface(target, depth);
    if (((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_HAL, target, &device) == 0) {
        state(device, D3DRENDERSTATE_CULLMODE, 1);
        state(device, D3DRENDERSTATE_ZENABLE, 1);
        state(device, D3DRENDERSTATE_ZFUNC, CMP_ALWAYS);
        put("  far");
        word("bits", format->bit_count);
        word("zmask", format->green_mask);
        clear(device, 3, 0, HALF_F, 0);
        draw(device, ONE_F, 0xffff0000u);
        word("pixel", peek(target, 3, 3, &hr) & 0xffffffu);
        state(device, D3DRENDERSTATE_ZENABLE, 0);
        clear(device, 3, 0, HALF_F, 0);
        draw(device, ONE_F, 0xffff0000u);
        word("off", peek(target, 3, 3, &hr) & 0xffffffu);
        state(device, D3DRENDERSTATE_ZENABLE, 1);
        put(" slope");
        clear(device, 3, 0, HALF_F, 0);
        slope(device);
        for (i = 2; i <= 6; i++) {
            word("p", peek(target, i, 3, &hr) & 0xffffffu);
        }
        put("\r\n");
        ((CALL1)SLOT(device, 2))(device);
    }
    target->vtbl->delete_attached_surface(target, 0, depth);
    depth->vtbl->release(depth);
    target->vtbl->release(target);
}

/*
 * 列挙の並びと、ステンシルの無い面の Clear の答え、24 ビットの深度を持つ 32 ビットの面の測定。16 ビットの描いた値は実機ごとに丸めが違い、
 * ここでは測らない (guest/d3d7halcopy.c が比べる)。Lock が 16 ビットになる 24 ビットの形式は、列挙の行だけ。
 */
static void formats(DD *dd, void *d3d) {
    DWORD i;
    put("hal\r\n");
    depth_count = 0;
    ((ENUM)SLOT(d3d, 6))(d3d, &GUID_HAL, (void *)each_depth, NULL);
    for (i = 0; i < depth_count; i++) {
        put("  listed");
        word("flags", depths[i].flags);
        word("bits", depths[i].bit_count);
        word("zmask", depths[i].green_mask);
        word("smask", depths[i].blue_mask);
        put("\r\n");
    }
    refused(dd, d3d, &GUID_HAL, 0x4000u);
    for (i = 0; i < depth_count; i++) {
        if (depths[i].bit_count == 32) {
            with(dd, d3d, &GUID_HAL, 0x4000u, &depths[i]);
            sweep(dd, d3d, &depths[i]);
        }
        if (depths[i].bit_count != 24) {
            beyond(dd, d3d, &depths[i]);
        }
    }
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzhal: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    formats(dd, d3d);
    put("ddzhal: exit\r\n");
    ExitProcess(42);
}

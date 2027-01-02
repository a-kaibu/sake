/*
 * Direct3D 7 のソフトウェアの装置 (RGB Emulation と MMX Emulation) ごと、列挙される深度の形式ごとの深度テストの細かさ、深度の面に残るバイト、ステンシルの比較と操作。
 *
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。描画先と深度の面だけを作り、面の間の転送はしない。
 */
#include "ddzdraw.h"

/* ステンシルの無い深度の面がある装置の Clear の、知らない桁を含む旗。描画先を青にしてから赤で消し、答えと画素を書く。 */
static void odd(DD *dd, void *d3d) {
    static const DWORD FLAGS[] = {2, 3, 6, 7, 8, 9, 10, 11, 0x12, 0x102, 0x80000000u, 0x80000002u, 0x80000003u};
    SURFACE *target = make(dd, 0x2040u | 0x800u, NULL);
    SURFACE *depth = make(dd, 0x20000u | 0x800u, &depths[0]);
    void *device = NULL;
    DWORD i;
    HRESULT hr;
    if (target == NULL || depth == NULL) {
        return;
    }
    target->vtbl->add_attached_surface(target, depth);
    if (((CREATE_DEVICE)SLOT(d3d, 4))(d3d, &GUID_RGB, target, &device) == 0) {
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            clear(device, 3, 0xff0000ffu, ONE_F, 0);
            word("odd", FLAGS[i]);
            word("hr", (DWORD)clear(device, FLAGS[i], 0xffff0000u, 0, 0));
            word("pixel", peek(target, 3, 3, &hr) & 0xffffffu);
            word("depth", peek(depth, 3, 3, &hr) & 0xffffu);
            put("\r\n");
        }
        ((CALL1)SLOT(device, 2))(device);
    }
    target->vtbl->delete_attached_surface(target, 0, depth);
    depth->vtbl->release(depth);
    target->vtbl->release(target);
}

static void kind(const char *name, DD *dd, void *d3d, const GUID *guid, DWORD memory) {
    DWORD i;
    put(name);
    put("\r\n");
    depth_count = 0;
    ((ENUM)SLOT(d3d, 6))(d3d, guid, (void *)each_depth, NULL);
    refused(dd, d3d, guid, memory);
    for (i = 0; i < depth_count; i++) {
        with(dd, d3d, guid, memory, &depths[i]);
    }
}

void entry(void) {
    DD *dd = NULL;
    void *d3d = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddzdraw: start\r\n");
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("level", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    line("query", (DWORD)dd->vtbl->query_interface(dd, &IID_D3D7, &d3d));
    kind("rgb", dd, d3d, &GUID_RGB, 0x800u);
    kind("mmx", dd, d3d, &GUID_MMX, 0x800u);
    odd(dd, d3d);
    put("ddzdraw: exit\r\n");
    ExitProcess(42);
}

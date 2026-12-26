/*
 * ID3D11Device3::WriteToSubresource と ReadFromSubresource の答え: 受ける資源と使い方、写した状態、箱、行の歩幅。
 */
#include "d3d11paint.h"

typedef DWORD(WINAPI *WRITE_SUB)(void *device, void *resource, DWORD sub, const DWORD *box, const void *data, DWORD row, DWORD depth);
typedef DWORD(WINAPI *READ_SUB)(void *device, void *data, DWORD row, DWORD depth, void *resource, DWORD sub, const DWORD *box);

static DWORD words[64], got[64];

static void report(const char *name, DWORD value) {
    put(name);
    put_value("v", value);
    done();
}

static void clear_got(void) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        got[i] = 0xCCCCCCCC;
    }
}

/* 直ちの文脈で、番 0 を staging へ写して左上の 3 行の先頭の語を読む。 */
static void look(const char *name, void *resource, TEXTURE2 desc) {
    TEXTURE2 copy = desc;
    MAPPED mapped;
    void *staging;
    DWORD y;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    copy.misc = 0;
    staging = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, staging, resource);
    put(name);
    if (CTX(MAP_CALL, CONTEXT2_MAP)(context, staging, 0, 1, 0, &mapped) == 0) {
        for (y = 0; y < 3; y++) {
            const DWORD *row = (const DWORD *)((const unsigned char *)mapped.data + y * mapped.row);
            put_value("a", row[0]);
            put_value("b", row[1]);
        }
        CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, staging, 0);
    }
    done();
    release(staging);
}

static void write(const char *name, void *resource, DWORD sub, const DWORD *box, DWORD row) {
    DWORD hr = DEV(WRITE_SUB, DEVICE3_WRITE_TO_SUBRESOURCE)(device, resource, sub, box, words, row, 0);
    report(name, hr);
}

static void read(const char *name, void *resource, DWORD sub, const DWORD *box, DWORD row) {
    DWORD hr;
    clear_got();
    hr = DEV(READ_SUB, DEVICE3_READ_FROM_SUBRESOURCE)(device, got, row, 0, resource, sub, box);
    put(name);
    put_value("hr", hr);
    put_value("w0", got[0]);
    put_value("w1", got[1]);
    put_value("w4", got[4]);
    put_value("w5", got[5]);
    done();
}

static void kind(const char *name, DWORD usage, DWORD bind, DWORD cpu) {
    TEXTURE2 desc = {4, 4, 1, 1, BYTES, 1, 0, usage, bind, cpu, 0};
    INITIAL data = {words, 16, 0};
    void *made = NULL;
    MAPPED mapped;
    DWORD hr, mapped_hr;
    put(name);
    hr = DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &desc, &data, &made);
    put_value("create", hr);
    done();
    if (hr != 0) {
        return;
    }
    write("write.unmapped", made, 0, NULL, 16);
    read("read.unmapped", made, 0, NULL, 16);
    mapped_hr = CTX(MAP_CALL, CONTEXT2_MAP)(context, made, 0, usage == USAGE_DYNAMIC ? 4 : 2, 0, NULL);
    report("map.null", mapped_hr);
    if (mapped_hr == 0) {
        write("write.mapped", made, 0, NULL, 16);
        read("read.mapped", made, 0, NULL, 16);
        CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, made, 0);
    }
    (void)mapped;
    release(made);
}

void entry(void) {
    DWORD i;
    TEXTURE2 desc = {4, 4, 2, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    DWORD box[6] = {1, 1, 0, 3, 3, 1}, outside[6] = {2, 2, 0, 6, 6, 1}, empty[6] = {1, 1, 0, 1, 3, 1};
    DWORD buffer_desc[6] = {32, USAGE_DEFAULT, BIND_VB, 0, 0, 0};
    void *made = NULL, *plain = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11subres: start\r\n");
    open_device();
    for (i = 0; i < 64; i++) {
        words[i] = 0x01010101 * (i + 1);
    }
    kind("default", USAGE_DEFAULT, BIND_SRV, 0);
    kind("default.cpu.write", USAGE_DEFAULT, BIND_SRV, CPU_WRITE);
    kind("default.cpu.read", USAGE_DEFAULT, BIND_SRV, CPU_READ);
    kind("default.nobind", USAGE_DEFAULT, 0, 0);
    kind("dynamic", USAGE_DYNAMIC, BIND_SRV, CPU_WRITE);
    kind("staging", USAGE_STAGING, 0, CPU_READ | CPU_WRITE);
    DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_2D)(device, &desc, NULL, &made);
    report("mips.created", made != NULL);
    if (made) {
        write("write.mip1", made, 1, NULL, 8);
        write("write.sub2", made, 2, NULL, 8);
        write("write.box", made, 0, box, 16);
        write("write.outside", made, 0, outside, 16);
        write("write.empty", made, 0, empty, 16);
        look("after.box", made, desc);
        read("read.box", made, 0, box, 16);
        read("read.mip1", made, 1, NULL, 8);
        read("read.sub2", made, 2, NULL, 8);
        read("read.outside", made, 0, outside, 16);
        read("read.empty", made, 0, empty, 16);
        report("write.null.data", DEV(WRITE_SUB, DEVICE3_WRITE_TO_SUBRESOURCE)(device, made, 0, NULL, NULL, 16, 0));
        report("read.null.data", DEV(READ_SUB, DEVICE3_READ_FROM_SUBRESOURCE)(device, NULL, 16, 0, made, 0, NULL));
    }
    DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, buffer_desc, NULL, &plain);
    write("write.buffer", plain, 0, NULL, 0);
    read("read.buffer", plain, 0, NULL, 0);
    put("d3d11subres: end\r\n");
    ExitProcess(42);
}

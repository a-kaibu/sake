/* imagehlp の証明書の表のゲストの共通部分: 像の組み立てと、結果の出力。 */
#pragma once

#include "out.h"

typedef struct {
    DWORD length;
    unsigned short revision;
    unsigned short type;
    unsigned char body[64];
} CERTIFICATE;

IMPORT BOOL WINAPI ImageGetCertificateHeader(HANDLE file, DWORD index, void *header);
IMPORT BOOL WINAPI ImageGetCertificateData(HANDLE file, DWORD index, void *certificate, DWORD *length);
IMPORT BOOL WINAPI ImageEnumerateCertificates(HANDLE file, unsigned short type, DWORD *count, DWORD *indices, DWORD room);
IMPORT BOOL WINAPI ImageAddCertificate(HANDLE file, const void *certificate, DWORD *index);
IMPORT BOOL WINAPI ImageRemoveCertificate(HANDLE file, DWORD index);

#define IMAGE 0x1000
static unsigned char image[IMAGE];
static DWORD image_size;
static unsigned char read_back[IMAGE];
static const char NAME[] = "imagecert.bin";

static inline void half(unsigned char *at, unsigned int value) {
    at[0] = (unsigned char)value;
    at[1] = (unsigned char)(value >> 8);
}
static inline void word(unsigned char *at, unsigned int value) {
    half(at, value);
    half(at + 2, value >> 16);
}
static inline void fill(unsigned char *at, DWORD count, unsigned char seed) {
    for (DWORD i = 0; i < count; i++) {
        at[i] = (unsigned char)(seed + i * 7);
    }
}

/* 組み立ての違い。 */
typedef struct {
    int certificates;   /* 証明書の数 */
    int directories;    /* 見出しのデータディレクトリの数 */
    int debug;          /* .debug の節を持つ */
    DWORD overlay;      /* 節の後ろ、表の前の長さ */
} SHAPE;

static inline void section(int n, const char *name, DWORD raw, DWORD size, DWORD flags, DWORD virtual_address) {
    unsigned char *h = image + 0x80 + 24 + 224 + 40 * n;
    for (int i = 0; i < 8 && name[i] != 0; i++) {
        h[i] = (unsigned char)name[i];
    }
    word(h + 8, size);
    word(h + 12, virtual_address);
    word(h + 16, size);
    word(h + 20, raw);
    word(h + 36, flags);
}

static inline void build(SHAPE shape) {
    for (DWORD i = 0; i < IMAGE; i++) {
        image[i] = 0;
    }
    image[0] = 'M';
    image[1] = 'Z';
    word(image + 0x3c, 0x80);
    image[0x80] = 'P';
    image[0x81] = 'E';
    half(image + 0x84, 0x14c);
    half(image + 0x86, shape.debug ? 4 : 3);
    half(image + 0x94, 224);
    half(image + 0x96, 0x102);
    unsigned char *o = image + 0x98;
    half(o, 0x10b);
    o[2] = 14;
    word(o + 4, 0x200);
    word(o + 16, 0x1000);
    word(o + 28, 0x400000);
    word(o + 32, 0x1000);
    word(o + 36, 0x200);
    half(o + 40, 4);
    half(o + 48, 4);
    word(o + 56, 0x5000);
    word(o + 60, 0x400);
    word(o + 64, 0x11223344);
    half(o + 68, 3);
    word(o + 92, (DWORD)shape.directories);
    section(0, ".text", 0x400, 0x200, 0x60000020, 0x1000);
    section(1, ".data", 0x600, 0x200, 0xc0000040, 0x2000);
    section(2, ".bss", 0, 0, 0xc0000080, 0x3000);
    DWORD end = 0x800;
    if (shape.debug) {
        section(3, ".debug", 0x800, 0x200, 0x42000040, 0x4000);
        fill(image + 0x800, 0x200, 0x40);
        end = 0xa00;
    }
    fill(image + 0x400, 0x200, 1);
    fill(image + 0x600, 0x200, 3);
    fill(image + end, shape.overlay, 5);
    end += shape.overlay;
    if (shape.certificates != 0) {
        while (end % 8 != 0) {
            end++;
        }
        DWORD start = end;
        static const DWORD bodies[3] = {5, 8, 12};
        static const unsigned short types[3] = {2, 2, 1};
        for (int i = 0; i < shape.certificates; i++) {
            DWORD length = 8 + bodies[i];
            word(image + end, length);
            half(image + end + 4, 0x200);
            half(image + end + 6, types[i]);
            fill(image + end + 8, bodies[i], (unsigned char)(0x10 * (i + 1)));
            end += length;
            while (end % 8 != 0) {
                end++;
            }
        }
        word(o + 96 + 32, start);
        word(o + 96 + 36, end - start);
    }
    image_size = end;
}

static inline void store(const char *name, DWORD size) {
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    DWORD written = 0;
    WriteFile(file, image, size, &written, NULL);
    CloseHandle(file);
}

static inline HANDLE open_with(DWORD access) {
    return CreateFileA(NAME, access, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
}

static inline DWORD mix(const unsigned char *data, DWORD size) {
    DWORD h = 0x811c9dc5u;
    for (DWORD i = 0; i < size; i++) {
        h = (h ^ data[i]) * 0x01000193u;
    }
    return h;
}

static inline void dump(const unsigned char *bytes, DWORD size) {
    static const char digits[] = "0123456789abcdef";
    char text[2 * 32 + 3];
    for (DWORD at = 0; at < size; at += 32) {
        DWORD n = 0;
        for (DWORD i = at; i < size && i < at + 32; i++) {
            text[n++] = digits[bytes[i] >> 4];
            text[n++] = digits[bytes[i] & 15];
        }
        text[n++] = '\r';
        text[n++] = '\n';
        text[n] = 0;
        put("    ");
        put(text);
    }
}

static inline void file_state(HANDLE file) {
    DWORD position = SetFilePointer(file, 0, NULL, 1);
    DWORD size = GetFileSize(file, NULL);
    DWORD got = 0;
    SetFilePointer(file, 0, NULL, 0);
    ReadFile(file, read_back, IMAGE, &got, NULL);
    SetFilePointer(file, (LONG)position, NULL, 0);
    line("  size", size);
    line("  mix", mix(read_back, got));
    line("  checksum", *(DWORD *)(read_back + 0xd8));
    line("  table", *(DWORD *)(read_back + 0x118));
    line("  length", *(DWORD *)(read_back + 0x11c));
    line("  position", position);
    if (got > 0x800) {
        dump(read_back + 0x800, got - 0x800 > 0x80 ? 0x80 : got - 0x800);
    }
}

static inline void header(HANDLE file, DWORD index) {
    CERTIFICATE c;
    fill((unsigned char *)&c, sizeof(c), 0xcc);
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageGetCertificateHeader(file, index, &c);
    DWORD error = GetLastError();
    line("header", index);
    line("  ok", (DWORD)ok);
    line("  error", error);
    dump((unsigned char *)&c, 16);
}

static inline void data(HANDLE file, DWORD index, DWORD room, int null) {
    static unsigned char out_bytes[128];
    for (int i = 0; i < 128; i++) {
        out_bytes[i] = 0xee;
    }
    DWORD length = room;
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageGetCertificateData(file, index, null ? NULL : out_bytes, &length);
    DWORD error = GetLastError();
    line("data", index);
    line("  room", room);
    line("  ok", (DWORD)ok);
    line("  error", error);
    line("  length", length);
    line("  mix", mix(out_bytes, 128));
}

static inline void enumerate(HANDLE file, unsigned short type, DWORD room, int list) {
    DWORD indices[8];
    for (int i = 0; i < 8; i++) {
        indices[i] = 0xeeeeeeee;
    }
    DWORD count = 0x77;
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageEnumerateCertificates(file, type, &count, list ? indices : NULL, room);
    DWORD error = GetLastError();
    line("enumerate", type);
    line("  room", room);
    line("  ok", (DWORD)ok);
    line("  error", error);
    line("  count", count);
    line("  mix", mix((unsigned char *)indices, sizeof(indices)));
}

static CERTIFICATE added;
static inline void adding(HANDLE file, DWORD length, unsigned short revision, unsigned short type) {
    fill((unsigned char *)&added, sizeof(added), 0x90);
    added.length = length;
    added.revision = revision;
    added.type = type;
    DWORD index = 0x77;
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageAddCertificate(file, &added, &index);
    DWORD error = GetLastError();
    line("add", length);
    line("  ok", (DWORD)ok);
    line("  error", error);
    line("  index", index);
    file_state(file);
}

static inline void removing(HANDLE file, DWORD index) {
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageRemoveCertificate(file, index);
    DWORD error = GetLastError();
    line("remove", index);
    line("  ok", (DWORD)ok);
    line("  error", error);
    file_state(file);
}

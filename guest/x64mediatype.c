/*
 * x64 の msdmo の DMO_MEDIA_TYPE (Mo*MediaType)。型は 88 バイトで、持ち主・書式の大きさ・書式の番地が 64・72・80 バイト目にある。
 * 構造体は 0xCC で埋めてから渡す。呼んだ側の型は 16 個の 4 バイトの語 (持ち主の前の詰め物まで)、関数が作った新しいブロックは 15 個を書く。書式の番地は、NULL なら 0、呼んだ側のブロックなら =、他は新しいブロックの
 * HeapSize (呼んだ側の型から写したときは、その後に初めのバイト)。新しいブロックの中身と、新しいブロックの詰め物 (size の後の 4 バイトを含み、ヒープに残っていた値が出る) と、作った型の持ち主より前の語は決まらないので書かない。x64 は 4 GiB 近い書式も取れて sake の 32 ビットの番地の空間には取れないので、大きすぎる書式の答えは 32 ビットの guest/mediatype.c で確かめる。持ち主は 0 か u (渡したもの) で書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT unsigned long long WINAPI HeapSize(HANDLE heap, DWORD flags, const void *block);
IMPORT long WINAPI MoInitMediaType(void *type, DWORD size);
IMPORT long WINAPI MoFreeMediaType(void *type);
IMPORT long WINAPI MoCopyMediaType(void *to, const void *from);
IMPORT long WINAPI MoCreateMediaType(void **type, DWORD size);
IMPORT long WINAPI MoDeleteMediaType(void *type);
IMPORT long WINAPI MoDuplicateMediaType(void **to, const void *from);
IMPORT void *WINAPI CoTaskMemAlloc(unsigned long long size);

typedef struct {
    DWORD words[15];
    DWORD gap;
    void *owner;
    DWORD size;
    DWORD padding;
    unsigned char *format;
} TYPE;

static int owner_object;

static void show(const char *label, long got, const TYPE *type, const void *known, int from, int to) {
    const DWORD *words = (const DWORD *)type;
    int at;
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    for (at = from; type != NULL && at < to; at++) {
        put(" ");
        put_hex(words[at]);
    }
    if (type != NULL) {
        put(" owner=");
        put(type->owner == NULL ? "0" : type->owner == &owner_object ? "u" : "other");
        put(" size=");
        put_hex(type->size);
        if (from == 0 && to == 16) {
            put(" padding=");
            put_hex(type->padding);
        }
        put(" format=");
        if (type->format == NULL) {
            put("0");
        } else if (type->format == known) {
            put("=");
        } else if (type->format == (unsigned char *)0xCCCCCCCCCCCCCCCCull) {
            put("c");
        } else {
            put("*");
            put_hex((DWORD)HeapSize(GetProcessHeap(), 0, type->format));
            if (known != NULL) {
                put(",");
                put_hex((DWORD)type->format[0]);
            }
        }
    }
    put("\r\n");
    SetLastError(1234u);
}

static void fill(TYPE *type) {
    unsigned char *bytes = (unsigned char *)type;
    unsigned long long at;
    for (at = 0; at < sizeof(TYPE); at++) {
        bytes[at] = 0xCC;
    }
}

static void sample(TYPE *type, DWORD size, unsigned char *format) {
    int at;
    for (at = 0; at < 15; at++) {
        type->words[at] = 0x100u + (DWORD)at;
    }
    type->gap = 0x200u;
    type->owner = &owner_object;
    type->size = size;
    type->padding = 0x300u;
    type->format = format;
}

static unsigned char *block(void) {
    unsigned char *made = CoTaskMemAlloc(5);
    DWORD at;
    for (at = 0; at < 5; at++) {
        made[at] = (unsigned char)(0xA0 + at);
    }
    return made;
}

void entry(void) {
    static TYPE type, from;
    TYPE *made = NULL;
    long got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64mediatype: start\r\n");
    SetLastError(1234u);
    show("init.null", MoInitMediaType(NULL, 0), NULL, NULL, 0, 0);
    fill(&type);
    show("init.5", MoInitMediaType(&type, 5), &type, NULL, 0, 16);
    show("free", MoFreeMediaType(&type), &type, NULL, 0, 16);
    sample(&from, 5, block());
    fill(&type);
    show("copy", MoCopyMediaType(&type, &from), &type, from.format, 0, 16);
    show("copy.free", MoFreeMediaType(&type), &type, NULL, 0, 16);
    show("create.null", MoCreateMediaType(NULL, 0), NULL, NULL, 0, 0);
    got = MoCreateMediaType((void **)&made, 5);
    show("create.5", got, made, NULL, 16, 16);
    line("create.size ", (DWORD)HeapSize(GetProcessHeap(), 0, made));
    show("delete", MoDeleteMediaType(made), NULL, NULL, 0, 0);
    made = NULL;
    got = MoDuplicateMediaType((void **)&made, &from);
    show("duplicate", got, made, from.format, 0, 15);
    line("duplicate.size ", (DWORD)HeapSize(GetProcessHeap(), 0, made));
    show("duplicate.delete", MoDeleteMediaType(made), NULL, NULL, 0, 0);
    show("duplicate.null", MoDuplicateMediaType(NULL, &from), NULL, NULL, 0, 0);
    put("x64mediatype: exit\r\n");
    ExitProcess(42);
}

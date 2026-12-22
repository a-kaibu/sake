/* d3dcompiler_47.dll の宣言と、測るためのシェーダーの入れ物 (DXBC) の組み立て。SDK のヘッダには依存しない。 */
#ifndef SAKE_GUEST_D3DCOMPILER_H
#define SAKE_GUEST_D3DCOMPILER_H

#include "out.h"
#include "sehseen.h"

IMPORT DWORD WINAPI D3DCreateBlob(DWORD size, void **blob);
IMPORT DWORD WINAPI D3DGetBlobPart(const void *data, DWORD size, DWORD part, DWORD flags, void **blob);
IMPORT DWORD WINAPI D3DSetBlobPart(const void *data, DWORD size, DWORD part, DWORD flags, const void *content, DWORD content_size, void **blob);
IMPORT DWORD WINAPI D3DGetInputSignatureBlob(const void *data, DWORD size, void **blob);
IMPORT DWORD WINAPI D3DGetOutputSignatureBlob(const void *data, DWORD size, void **blob);
IMPORT DWORD WINAPI D3DGetInputAndOutputSignatureBlob(const void *data, DWORD size, void **blob);
IMPORT DWORD WINAPI D3DGetDebugInfo(const void *data, DWORD size, void **blob);
IMPORT DWORD WINAPI D3DStripShader(const void *data, DWORD size, DWORD flags, void **blob);

typedef DWORD(WINAPI *COUNT)(void *self);
typedef void *(WINAPI *POINTER)(void *self);
typedef DWORD(WINAPI *QUERY)(void *self, const void *iid, void **found);

enum {
    BLOB_QUERY_INTERFACE,
    BLOB_ADD_REF,
    BLOB_RELEASE,
    BLOB_GET_BUFFER_POINTER,
    BLOB_GET_BUFFER_SIZE,
}; /* ID3DBlob */

#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])

/* 書かれていないことの印。 */
#define KEPT ((void *)0xAAAAAAAAu)

/* 一行を溜めてから一度に書く。 */
static char row[4096];
static DWORD row_length;

static void text(const char *more) {
    while (*more != 0 && row_length < sizeof row) {
        row[row_length++] = *more++;
    }
}

static void hex(DWORD value) {
    char digits[9];
    int at = 8;
    digits[8] = 0;
    do {
        DWORD nibble = value & 0xFu;
        digits[--at] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
        value >>= 4;
    } while (value != 0);
    text(digits + at);
}

static void field(const char *name, DWORD value) {
    text(name);
    hex(value);
}

static void end_row(void) {
    DWORD written = 0;
    text("\r\n");
    WriteFile(out, row, row_length, &written, NULL);
    row_length = 0;
}

/* 入れ物の検査和: 先頭 20 バイトの後ろの MD5 で、最後の区画の並びだけが違う。 */
static const DWORD SINES[64] = {
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1,
    0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453,
    0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942,
    0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05,
    0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d,
    0x85845dd1, 0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
};
static const unsigned char TURNS[16] = {7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21};

static void mix(DWORD *state, const DWORD *block) {
    DWORD a = state[0], b = state[1], c = state[2], d = state[3], i;
    for (i = 0; i < 64; i++) {
        DWORD f, g, turn = TURNS[i / 16 * 4 + i % 4], sum;
        if (i < 16) {
            f = (b & c) | (~b & d);
            g = i;
        } else if (i < 32) {
            f = (d & b) | (~d & c);
            g = (5 * i + 1) % 16;
        } else if (i < 48) {
            f = b ^ c ^ d;
            g = (3 * i + 5) % 16;
        } else {
            f = c ^ (b | ~d);
            g = 7 * i % 16;
        }
        sum = a + f + SINES[i] + block[g];
        a = d;
        d = c;
        c = b;
        b += sum << turn | sum >> (32 - turn);
    }
    state[0] += a;
    state[1] += b;
    state[2] += c;
    state[3] += d;
}

static void checksum(const unsigned char *data, DWORD size, DWORD *state) {
    DWORD block[16], at = 0, i, left, head;
    unsigned char *bytes = (unsigned char *)block;
    state[0] = 0x67452301;
    state[1] = 0xefcdab89;
    state[2] = 0x98badcfe;
    state[3] = 0x10325476;
    for (; size - at >= 64; at += 64) {
        for (i = 0; i < 64; i++) {
            bytes[i] = data[at + i];
        }
        mix(state, block);
    }
    left = size - at;
    head = left < 56 ? 4 : 0;
    for (i = 0; i < 16; i++) {
        block[i] = 0;
    }
    for (i = 0; i < left; i++) {
        bytes[head + i] = data[at + i];
    }
    bytes[head + left] = 0x80;
    if (head == 0) {
        mix(state, block);
        for (i = 0; i < 16; i++) {
            block[i] = 0;
        }
    }
    block[0] = size * 8;
    block[15] = size * 2 | 1;
    mix(state, block);
}

/* 入れ物の頭の検査和を付ける。 */
static void seal(DWORD *words) {
    checksum((const unsigned char *)words + 20, words[6] - 20, words + 1);
}

/* 組み立てた入れ物。 */
static DWORD box[1024];

/* 4 文字の印を空白で並べた `tags` の区画を持つ入れ物を `box` に作り、大きさを返す。区画の中身は、印の後ろの数字の数の
 * バイト (無ければ 8) で、入れ物の中の位置と印から決まる。 */
static DWORD build(const char *tags) {
    unsigned char *bytes = (unsigned char *)box;
    DWORD many = 0, at, i;
    const char *scan;
    for (scan = tags; *scan != 0;) {
        many++;
        while (*scan != 0 && *scan != ' ') {
            scan++;
        }
        while (*scan == ' ') {
            scan++;
        }
    }
    at = 32 + 4 * many;
    many = 0;
    for (scan = tags; *scan != 0;) {
        DWORD size = 0, digits = 0;
        box[8 + many] = at;
        for (i = 0; i < 4; i++) {
            bytes[at + i] = (unsigned char)scan[i];
        }
        for (scan += 4; *scan >= '0' && *scan <= '9'; scan++) {
            size = size * 10 + (DWORD)(*scan - '0');
            digits++;
        }
        if (digits == 0) {
            size = 8;
        }
        for (i = 0; i < 4; i++) {
            bytes[at + 4 + i] = (unsigned char)(size >> (8 * i));
        }
        for (i = 0; i < size; i++) {
            bytes[at + 8 + i] = (unsigned char)(0x11 * (many + 1) + i);
        }
        at += 8 + size;
        many++;
        while (*scan == ' ') {
            scan++;
        }
    }
    bytes[0] = 'D';
    bytes[1] = 'X';
    bytes[2] = 'B';
    bytes[3] = 'C';
    box[5] = 1;
    box[6] = at;
    box[7] = many;
    seal(box);
    return at;
}

/* `words` を入れ物として書く: 印・版・大きさ・検査和の正しさと、区画ごとの印・位置・大きさ・中身の先頭のバイト。 */
static void show_box(const unsigned char *bytes, DWORD size) {
    const DWORD *words = (const DWORD *)bytes;
    DWORD sum[4], i, k;
    if (size < 32 || words[0] != 0x43425844u) {
        text(" raw");
        for (i = 0; i < size && i < 64; i++) {
            field(i % 4 == 0 ? " " : ".", bytes[i]);
        }
        return;
    }
    checksum(bytes + 20, size - 20, sum);
    field(" box v=", words[5]);
    field(" total=", words[6]);
    field(" sum=", sum[0] == words[1] && sum[1] == words[2] && sum[2] == words[3] && sum[3] == words[4]);
    for (i = 0; i < words[7]; i++) {
        const unsigned char *chunk = bytes + words[8 + i];
        char tag[6];
        tag[0] = ' ';
        for (k = 0; k < 4; k++) {
            tag[1 + k] = (char)chunk[k];
        }
        tag[5] = 0;
        text(tag);
        field("@", words[8 + i]);
        field("+", *(const DWORD *)(chunk + 4));
        if (*(const DWORD *)(chunk + 4) != 0) {
            field(":", chunk[8]);
        }
    }
}

/* 答えと、できた ID3DBlob の中身を一行に書いて放す。 */
static void show_answer(DWORD result, void *blob) {
    DWORD error = GetLastError();
    field(" ", result);
    if (error != 1234) {
        field(" error=", error);
    }
    if (blob == KEPT) {
        text(" kept");
    } else if (blob == NULL) {
        text(" null");
    } else {
        DWORD size = SLOT(COUNT, blob, BLOB_GET_BUFFER_SIZE)(blob);
        field(" size=", size);
        show_box(SLOT(POINTER, blob, BLOB_GET_BUFFER_POINTER)(blob), size);
        SLOT(COUNT, blob, BLOB_RELEASE)(blob);
    }
    end_row();
}

/* d3dcompiler の関数を一つ呼び、答えか、DLL の中で起きた例外を一行に書く。 */
enum Call { GET, STRIP, SET, IN, OUT, IN_OUT, DEBUG, CREATE, CALLS };
static const char *const CALL_NAMES[CALLS] = {"get", "strip", "set", "in", "out", "in_out", "debug", "create"};

static struct {
    enum Call call;
    const void *data;
    DWORD size;
    DWORD part;
    DWORD flags;
    const void *content;
    DWORD content_size;
    void **blob;
    DWORD result;
} now;

static void *made;

static void dispatch(void) {
    switch (now.call) {
    case GET:
        now.result = D3DGetBlobPart(now.data, now.size, now.part, now.flags, now.blob);
        break;
    case STRIP:
        now.result = D3DStripShader(now.data, now.size, now.flags, now.blob);
        break;
    case SET:
        now.result = D3DSetBlobPart(now.data, now.size, now.part, now.flags, now.content, now.content_size, now.blob);
        break;
    case IN:
        now.result = D3DGetInputSignatureBlob(now.data, now.size, now.blob);
        break;
    case OUT:
        now.result = D3DGetOutputSignatureBlob(now.data, now.size, now.blob);
        break;
    case IN_OUT:
        now.result = D3DGetInputAndOutputSignatureBlob(now.data, now.size, now.blob);
        break;
    case DEBUG:
        now.result = D3DGetDebugInfo(now.data, now.size, now.blob);
        break;
    default:
        now.result = D3DCreateBlob(now.size, now.blob);
        break;
    }
}

/* DLL の中の例外: 番号と、読んだか書いたかを行に足して抜け出す。 */
static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    field(" raised=", record->code);
    field(" write=", record->info[0]);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* `now` の関数を呼ぶ。出力先の blob は、呼ぶ前は KEPT。 */
static void call(const char *name) {
    Registration frame;
    text(name);
    made = KEPT;
    SetLastError(1234);
    if (attempt(&frame, on_raise, dispatch) != 0) {
        end_row();
    } else {
        show_answer(now.result, made);
    }
}

/* 入れ物 `data` への呼び出しを `now` に組む。 */
static void about(enum Call which, const void *data, DWORD size, DWORD part, DWORD flags) {
    now.call = which;
    now.data = data;
    now.size = size;
    now.part = part;
    now.flags = flags;
    now.content = "abcd";
    now.content_size = 4;
    now.blob = &made;
}

/* `box` の番地 `at` に 4 バイトの値を書く。 */
static void patch(DWORD at, DWORD value) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        ((unsigned char *)box)[at + i] = (unsigned char)(value >> (8 * i));
    }
}

#endif

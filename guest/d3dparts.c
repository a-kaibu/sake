/*
 * シェーダーの入れ物 (DXBC) から部品を取り出す D3DGetBlobPart と四つの近道、ID3DBlob の方法、D3DCreateBlob の
 * 大きさの境目を、d3dcompiler_47.dll で確かめる。
 */
#include "d3dcompiler.h"

static const DWORD PARTS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 0x7fff, 0x8000, 0x8001, 0x8002, 0x8003, 0x8004, 0xffffffffu};
#define PART_COUNT (sizeof PARTS / sizeof PARTS[0])

/* 区画の印の全て (部品になるものと、ならないもの)。 */
static const char *const TAGS[] = {
    "ISGN", "ISG1", "OSGN", "OSG1", "OSG5", "PCSG", "PSG1", "SDBG", "SPDB", "Aon9", "XNAP", "XNAS", "PRIV",
    "RTS0", "ILDN", "ILDB", "SHDR", "SHEX", "RDEF", "STAT", "SFI0", "IFCE", "LIBF", "LIBH", "LFS0", "DXIL",
    "HASH", "PSV0", "CLI4", "FX10", "CTAB", "isgn", "SMID", "SDTL", "PERF", "CRPT", "RPLY",
};
#define TAG_COUNT (sizeof TAGS / sizeof TAGS[0])

/* 印の並べ方: 新しい版の印が前でも後ろでも選ばれ、同じ印は前のものが選ばれる。 */
static const char *const MIXES[] = {
    "RDEF ISGN ISG1 OSGN OSG1 OSG5 PCSG PSG1 SHDR SHEX STAT SFI0 SDBG SPDB Aon9 XNAP XNAS PRIV RTS0 ILDN ILDB",
    "ILDB ILDN RTS0 PRIV XNAS XNAP Aon9 SPDB SDBG SFI0 STAT SHEX SHDR PSG1 PCSG OSG5 OSG1 OSGN ISG1 ISGN RDEF",
    "ISGN4 ISGN8 OSGN4 OSGN8 PCSG4 PCSG8 SDBG4 SDBG8 PRIV4 PRIV8 RTS04 RTS08",
    "ISGN0 OSGN1 PCSG3 SDBG5 PRIV7 RTS00",
    "ISG1 OSGN",
    "ISGN OSG5",
    "ISGN OSG1 PCSG",
    "OSG1 OSGN",
    "OSGN OSG1",
    "OSG1 OSG5 OSGN",
    "OSGN ISGN",
    "OSGN PCSG",
    "PCSG OSGN ISGN",
    "OSG5 PSG1 ISG1",
    "PCSG8 PSG14 PSG15 ISGN OSGN ISG10",
    "SMID SDTL PERF CRPT",
    "",
};
#define MIX_COUNT (sizeof MIXES / sizeof MIXES[0])

/* 失敗でも、E_FAIL (部品が無い) は数だけ書く。 */
static void every_part(const char *name, const char *tags) {
    DWORD size = build(tags), i, missing = 0;
    text(name);
    text(" <");
    text(tags);
    text(">");
    end_row();
    for (i = 0; i < PART_COUNT; i++) {
        void *blob = KEPT;
        DWORD result = D3DGetBlobPart(box, size, PARTS[i], 0, &blob);
        if (result == 0x80004005u && blob == KEPT) {
            missing++;
        } else {
            field(" part ", PARTS[i]);
            SetLastError(1234);
            show_answer(result, blob);
        }
    }
    for (i = IN; i <= DEBUG; i++) {
        text(" ");
        about((enum Call)i, box, size, 0, 0);
        call(CALL_NAMES[i]);
    }
    field(" missing ", missing);
    end_row();
}

static const DWORD UNKNOWN[4] = {0, 0, 0x000000C0u, 0x46000000u};
static const DWORD BLOB[4] = {0x8BA5FB08u, 0x40E25195u, 0x980D58ACu, 0x02013A9Cu};
static const DWORD OTHER[4] = {0x12345678u, 0x9ABCDEF0u, 0x11223344u, 0x55667788u};

static void query(const char *name, void *blob, const DWORD *iid) {
    void *found = KEPT;
    DWORD error;
    SetLastError(1234);
    field(name, SLOT(QUERY, blob, BLOB_QUERY_INTERFACE)(blob, iid, &found));
    error = GetLastError();
    text(found == blob ? " same" : found == NULL ? " null" : " kept");
    field(" error ", error);
    end_row();
}

static void *asked;
static const DWORD *asked_iid;
static void **asked_out;

static void ask(void) {
    now.result = SLOT(QUERY, asked, BLOB_QUERY_INTERFACE)(asked, asked_iid, asked_out);
}

static void query_null(const char *name, const DWORD *iid, void **to) {
    Registration frame;
    asked_iid = iid;
    asked_out = to;
    made = KEPT;
    text(name);
    if (attempt(&frame, on_raise, ask) == 0) {
        field(" ", now.result);
    }
    text(made == KEPT ? " kept" : made == NULL ? " null" : " found");
    end_row();
}

static void blobs(void) {
    static const DWORD SIZES[] = {0, 1, 3, 4, 5, 8, 100, 0x7fffffffu, 0x80000000u, 0xffffff00u, 0xffffffe0u, 0xffffffe1u, 0xffffffffu};
    DWORD i;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        void *blob = KEPT;
        DWORD result, error;
        SetLastError(1234);
        result = D3DCreateBlob(SIZES[i], &blob);
        error = GetLastError();
        field("create ", SIZES[i]);
        field(" ", result);
        field(" error ", error);
        if (blob == KEPT) {
            text(" kept");
        } else {
            unsigned char *bytes = SLOT(POINTER, blob, BLOB_GET_BUFFER_POINTER)(blob);
            field(" size ", SLOT(COUNT, blob, BLOB_GET_BUFFER_SIZE)(blob));
            field(" aligned ", ((DWORD)bytes & 7u) == 0);
            if (SIZES[i] != 0) {
                bytes[0] = 0x5A;
                bytes[SIZES[i] - 1] = 0xA5;
            }
            field(" left ", SLOT(COUNT, blob, BLOB_RELEASE)(blob));
        }
        end_row();
    }
    about(CREATE, NULL, 4, 0, 0);
    now.blob = NULL;
    call("create, null out");
    now.blob = (void **)8;
    call("create, bad out");
    D3DCreateBlob(4, &asked);
    field("add_ref ", SLOT(COUNT, asked, BLOB_ADD_REF)(asked));
    field(" release ", SLOT(COUNT, asked, BLOB_RELEASE)(asked));
    end_row();
    query("query unknown ", asked, UNKNOWN);
    query("query blob ", asked, BLOB);
    query("query other ", asked, OTHER);
    query_null("query, null out", BLOB, NULL);
    query_null("query other, null out", OTHER, NULL);
    query_null("query, null iid", NULL, &made);
    query_null("query, null both", NULL, NULL);
    query_null("query, bad out", BLOB, (void **)8);
    query_null("query, bad iid", (const DWORD *)8, &made);
    for (i = 0; i < 4; i++) {
        DWORD left = SLOT(COUNT, asked, BLOB_RELEASE)(asked);
        field("release ", left);
        end_row();
        if (left == 0) {
            break;
        }
    }
}

void entry(void) {
    DWORD i, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    blobs();
    for (i = 0; i < TAG_COUNT; i++) {
        static char one[10] = "ZZZZ ";
        DWORD k;
        for (k = 0; k < 4; k++) {
            one[5 + k] = TAGS[i][k];
        }
        every_part("one", one);
    }
    for (i = 0; i < MIX_COUNT; i++) {
        every_part("mix", MIXES[i]);
    }
    size = build("ISGN SHDR");
    for (i = 0; i < 32; i++) {
        field("flag ", i);
        about(GET, box, size, 0, 1u << i);
        call("");
    }
    ExitProcess(42);
}

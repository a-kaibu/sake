/*
 * guest/crt/sakeweb.c の関数の証明 (CBMC。`sake-ci kani` が Kani に同梱の cbmc で一つずつ動かす)。ビルドする DLL と同じ本体を取り込み、ヒープと止まる口 (CrtUnsupported) だけをここで置く。サイトの無い部品だけを
 * 作るので、ウィンドウと互換層の口は呼ばれない。
 *
 * 証明の印: `/\* cbmc::proof unwind(回る回数の上限) *\/` の次の行が `void 名前(void) {`。
 */
#define SAKE_PROOF 1
#include "../sakeweb.c"

DWORD nondet_dword(void);
BOOL nondet_bool(void);

/* ヒープの一つのブロックと、貸した回数・返した回数。 */
static Browser block;
static BOOL full;
static int allocated;
static int freed;

HANDLE WINAPI GetProcessHeap(void) {
    return &block;
}

void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, UINT size) {
    static const Browser ZERO;
    __CPROVER_assert(heap == &block && flags == HEAP_ZERO_MEMORY && size == sizeof block, "部品の大きさの、0 で埋めたブロックを頼む");
    if (full) {
        return NULL;
    }
    block = ZERO;
    allocated++;
    return &block;
}

BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *freed_block) {
    __CPROVER_assert(heap == &block && flags == 0 && freed_block == &block, "作った部品のブロックを返す");
    freed++;
    return TRUE;
}

/* 止まる口は戻らない。止まるのは、部品の持たないインターフェイスを尋ねたときだけ。 */
static BOOL known;
void WINAPI CrtUnsupported(const char *api, const char *what) {
    (void)api;
    (void)what;
    __CPROVER_assert(!known, "部品の持つインターフェイスでは止まらない");
    __CPROVER_assume(FALSE);
}

/* 範囲: 全ての 128 ビットの IID と、ブロックを取れる・取れない場合。サイトの無い部品。 */
/* cbmc::proof unwind(3) */
void sakeweb_create(void) {
    GUID iid;
    void *got = &iid;
    Face *face;
    HRESULT result;
    iid.words[0] = nondet_dword();
    iid.words[1] = nondet_dword();
    iid.words[2] = nondet_dword();
    iid.words[3] = nondet_dword();
    full = nondet_bool();
    known = same(&iid, &IID_UNKNOWN) || same(&iid, &IID_OLE_OBJECT) || same(&iid, &IID_PERSIST_STREAM_INIT) || same(&iid, &IID_WEB_BROWSER2) || same(&iid, &IID_IN_PLACE_OBJECT);
    result = CreateWebBrowser(&iid, &got);
    if (full) {
        __CPROVER_assert(result == E_OUTOFMEMORY && got == NULL && allocated == 0, "ブロックが無ければ E_OUTOFMEMORY と NULL");
        return;
    }
    __CPROVER_assert(known && result == S_OK, "持つインターフェイスだけを S_OK で返す");
    face = got;
    __CPROVER_assert(face->owner == &block && block.refs == 1 && allocated == 1 && freed == 0, "返した口が部品のただ一つの参照を持つ");
    __CPROVER_assert(browser_face_addref(face) == 2 && browser_face_release(face) == 1 && freed == 0, "AddRef と Release は残りの数を返す");
    __CPROVER_assert(browser_face_release(face) == 0 && freed == 1, "最後の Release がブロックを一度だけ返す");
}

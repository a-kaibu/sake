// 在る鍵の hash_search の、戻り値と中身。
typedef struct node { char *key; void *data; struct node *next; } node;
typedef struct { int size; node **buckets; } table;
extern int printf(const char *, ...);
extern table *hash_create(int);
extern void *hash_search(table *, char *, void *, void (*)(void *));

static int x, y, z;
static node *made;
static const char *named(const void *p) {
    return !p ? "null" : p == &x ? "x" : p == &y ? "y" : p == &z ? "z" : p == made ? "node" : p == made->key ? "key" : "other";
}
static void replace(void *old) {
    printf("replacing %s holding %s\n", named(old), named(made->data));
}

int main(void) {
    table *t = hash_create(3);
    static char one[] = "k";
    made = hash_search(t, one, &x, replace);
    struct { void *datum; void (*function)(void *); } steps[] = {
        {&y, replace}, {0, 0}, {&x, 0}, {0, 0}, {&z, replace}, {&z, replace}, {0, replace}, {0, 0}, {0, replace}, {&x, 0}, {&x, replace}, {&x, 0},
    };
    for (unsigned i = 0; i < sizeof steps / sizeof steps[0]; i++) {
        void *got = hash_search(t, one, steps[i].datum, steps[i].function);
        printf("%s %d -> %s holding %s head %d next %d\n", named(steps[i].datum), steps[i].function != 0, named(got), named(made->data), t->buckets['k' % 3] == made, made->next != 0);
    }
    return 0;
}

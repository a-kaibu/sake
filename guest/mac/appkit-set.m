// What a set and a mutable set answer: which of equal objects they keep (strings and numbers compared by what
// they hold, other objects by -isEqual:), what removing releases and when, and the order they hand the
// objects back. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (instancetype)retain;
- (void)release;
- (void)dealloc;
- (BOOL)isEqual:(id)other;
- (NSUInteger)hash;
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char *)text;
- (const char *)UTF8String;
@end
@interface NSNumber : NSObject
+ (instancetype)numberWithInt:(int)value;
+ (instancetype)numberWithBool:(BOOL)value;
+ (instancetype)numberWithDouble:(double)value;
- (NSString *)stringValue;
@end
@interface NSArray : NSObject
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
+ (instancetype)arrayWithObjects:(id)first, ...;
@end
@interface NSSet : NSObject
+ (instancetype)set;
+ (instancetype)setWithObject:(id)object;
+ (instancetype)setWithObjects:(id)first, ...;
+ (instancetype)setWithArray:(NSArray *)array;
- (NSUInteger)count;
- (BOOL)containsObject:(id)object;
- (id)member:(id)object;
- (id)anyObject;
- (NSArray *)allObjects;
- (BOOL)isEqualToSet:(NSSet *)other;
- (void)enumerateObjectsUsingBlock:(void (^)(id object, BOOL *stop))block;
@end
@interface NSMutableSet : NSSet
- (void)addObject:(id)object;
- (void)removeObject:(id)object;
- (void)removeAllObjects;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

// The objects with no -isEqual: of their own, which the ones below answer without printing: whether a set asks
// one object about another of a different hash depends on where its table puts them.
static id plains[2];

// While the set itself is released, which object goes first depends on its table: they are counted instead.
static int quiet;
static int gone;

static void went(char name) {
    if (quiet) {
        gone++;
    } else {
        printf("  dealloc %c\n", name);
    }
}

// An object equal to every other of the same key, printing what it is asked and when it goes.
@interface Keyed : NSObject {
  @public
    int key;
    char name;
}
@end
@implementation Keyed
- (BOOL)isEqual:(id)other {
    if (other == plains[0] || other == plains[1]) {
        return 0;
    }
    printf("  isEqual %c %c\n", name, ((Keyed *)other)->name);
    return key == ((Keyed *)other)->key;
}
- (NSUInteger)hash {
    printf("  hash %c\n", name);
    return key;
}
- (void)dealloc {
    went(name);
    [super dealloc];
}
@end

// An object with no -isEqual: of its own.
@interface Plain : NSObject {
  @public
    char name;
}
@end
@implementation Plain
- (void)dealloc {
    went(name);
    [super dealloc];
}
@end

static Keyed *keyed(char name, int key) {
    Keyed *object = [[Keyed alloc] init];
    object->name = name;
    object->key = key;
    return object;
}

static Plain *plain(char name) {
    Plain *object = [[Plain alloc] init];
    object->name = name;
    return object;
}

static NSString *text(const char *bytes) {
    return [NSString stringWithUTF8String:bytes];
}

// The order a set hands its objects back is not documented, so what is printed is which of these it holds, and
// that -allObjects and the enumeration hand back as many as -count says, each of them held.
// Counted by the blocks: how many the enumeration handed back that the set holds, and how many it visited.
static NSUInteger held;
static int visited;

static void listed(const char *name, NSSet *set) {
    static const char *const known[] = {"apple", "banana", "cherry", "date", "elderberry", "x", "y"};
    NSArray *all = [set allObjects];
    printf("%s %lu [", name, [set count]);
    for (int at = 0; at < 7; at++) {
        if ([set containsObject:text(known[at])]) {
            printf(" %s", known[at]);
        }
    }
    held = 0;
    [set enumerateObjectsUsingBlock:^(id object, BOOL *stop) {
        if ([set member:object] == object) {
            held++;
        }
    }];
    printf(" ] all %lu enumerated %lu\n", [all count], held);
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    NSMutableSet *words = [NSMutableSet set];
    printf("empty %lu any %d contains %d\n", [words count], [words anyObject] == 0, [words containsObject:text("a")]);
    NSString *first = text("apple");
    NSString *second = text("apple");
    [words addObject:first];
    [words addObject:second];
    // (whether the two are one object is up to the string class, so it is not printed)
    printf("same text count %lu first kept %d contains %d\n", [words count],
           [words member:second] == first, [words containsObject:text("apple")]);
    [words addObject:text("banana")];
    [words addObject:text("cherry")];
    [words addObject:text("date")];
    [words addObject:text("elderberry")];
    listed("words", words);
    [words enumerateObjectsUsingBlock:^(id object, BOOL *stop) {
        visited++;
        *stop = visited == 2;
    }];
    printf("stopped after %d any %d\n", visited, [words containsObject:[words anyObject]]);
    [words removeObject:text("banana")];
    [words removeObject:text("missing")];
    listed("removed", words);
    [words addObject:text("banana")];
    listed("added again", words);
    printf("equal %d %d\n", [words isEqualToSet:[NSSet setWithObjects:text("date"), text("banana"), text("apple"), text("cherry"), text("elderberry"), (id)0]],
           [words isEqualToSet:[NSSet setWithObject:text("date")]]);
    [words removeAllObjects];
    listed("cleared", words);

    NSMutableSet *numbers = [NSMutableSet set];
    [numbers addObject:[NSNumber numberWithInt:1]];
    [numbers addObject:[NSNumber numberWithDouble:1.0]];
    [numbers addObject:[NSNumber numberWithBool:1]];
    [numbers addObject:[NSNumber numberWithDouble:1.5]];
    [numbers addObject:text("1")];
    printf("numbers %lu contains %d %d\n", [numbers count], [numbers containsObject:[NSNumber numberWithDouble:1.5]],
           [numbers containsObject:[NSNumber numberWithInt:2]]);

    NSSet *made = [NSSet setWithArray:[NSArray arrayWithObjects:text("x"), text("y"), text("x"), (id)0]];
    listed("array", made);

    NSMutableSet *objects = [[NSMutableSet alloc] init];
    Keyed *a = keyed('a', 7);
    Keyed *b = keyed('b', 7);
    Keyed *c = keyed('c', 8);
    printf("add a\n");
    [objects addObject:a];
    printf("add b\n");
    [objects addObject:b];
    printf("add c\n");
    [objects addObject:c];
    printf("count %lu\n", [objects count]);
    printf("member is a %d\n", [objects member:b] == a);
    printf("release\n");
    [a release];
    [b release];
    [c release];
    // (`b` is gone, and the set holds `a`: take it out through another equal object)
    Keyed *d = keyed('d', 7);
    printf("remove\n");
    [objects removeObject:d];
    printf("removed\n");
    [d release];
    printf("count %lu\n", [objects count]);

    Plain *p = plain('p');
    Plain *q = plain('q');
    plains[0] = p;
    plains[1] = q;
    [objects addObject:p];
    [objects addObject:q];
    printf("plain %lu %d %d\n", [objects count], [objects containsObject:p], [objects member:q] == q);
    [p release];
    [q release];
    printf("release set\n");
    quiet = 1;
    [objects release];
    quiet = 0;
    printf("gone %d\n", gone);
    printf("done\n");
    objc_autoreleasePoolPop(pool);
    return 0;
}

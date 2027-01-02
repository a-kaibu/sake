// The same source as kikizake's mac/objc/appkit-collections.m, whose output on macOS is the golden.
// What a mutable array and a mutable dictionary answer, step by step: the order of an array through
// adding, inserting, replacing and removing, and a dictionary's keys compared by what they hold (an equal
// string made another way finds the same entry). Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (void)release;
- (void)dealloc;
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char *)text;
- (const char *)UTF8String;
@end
@interface NSArray : NSObject
+ (instancetype)array;
+ (instancetype)arrayWithObject:(id)object;
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
- (id)objectAtIndexedSubscript:(NSUInteger)index;
- (id)firstObject;
- (id)lastObject;
@end
@interface NSMutableArray : NSArray
- (void)addObject:(id)object;
- (void)insertObject:(id)object atIndex:(NSUInteger)index;
- (void)replaceObjectAtIndex:(NSUInteger)index withObject:(id)object;
- (void)setObject:(id)object atIndexedSubscript:(NSUInteger)index;
- (void)removeObjectAtIndex:(NSUInteger)index;
- (void)removeLastObject;
- (void)removeAllObjects;
@end
@interface NSDictionary : NSObject
+ (instancetype)dictionary;
+ (instancetype)dictionaryWithObject:(id)object forKey:(id)key;
- (NSUInteger)count;
- (id)objectForKey:(id)key;
- (id)objectForKeyedSubscript:(id)key;
@end
@interface NSMutableDictionary : NSDictionary
- (void)setObject:(id)object forKey:(id)key;
- (void)setObject:(id)object forKeyedSubscript:(id)key;
- (void)removeObjectForKey:(id)key;
- (void)removeAllObjects;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static const char *said(NSString *string) {
    return string ? [string UTF8String] : "(nil)";
}

static void listed(const char *name, NSArray *array) {
    printf("%s %lu [", name, [array count]);
    for (NSUInteger index = 0; index < [array count]; index++) {
        printf(" %s", said([array objectAtIndex:index]));
    }
    printf(" ] first %s last %s\n", said([array firstObject]), said([array lastObject]));
}

static void looked(const char *name, NSDictionary *dictionary) {
    printf("%s %lu a %s b %s c %s\n", name, [dictionary count], said([dictionary objectForKey:@"a"]),
           said(dictionary[@"b"]), said([dictionary objectForKey:[NSString stringWithUTF8String:"c"]]));
}

@interface Noted : NSObject
@end
@implementation Noted
- (void)dealloc {
    printf("noted dealloc\n");
    [super dealloc];
}
@end

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    NSMutableArray *array = [NSMutableArray array];
    listed("empty", array);
    [array addObject:@"b"];
    [array addObject:@"d"];
    [array insertObject:@"a" atIndex:0];
    [array insertObject:@"c" atIndex:2];
    [array insertObject:@"e" atIndex:4];
    listed("inserted", array);
    [array replaceObjectAtIndex:1 withObject:@"B"];
    [array setObject:@"f" atIndexedSubscript:5];
    array[0] = @"A";
    listed("replaced", array);
    [array removeObjectAtIndex:2];
    [array removeLastObject];
    listed("removed", array);
    [array removeAllObjects];
    listed("cleared", array);
    listed("one", [NSArray arrayWithObject:@"x"]);
    NSMutableArray *made = [[NSMutableArray alloc] init];
    listed("made", made);

    NSMutableDictionary *dictionary = [NSMutableDictionary dictionary];
    looked("empty", dictionary);
    [dictionary setObject:@"1" forKey:@"a"];
    dictionary[@"b"] = @"2";
    [dictionary setObject:@"3" forKey:[NSString stringWithUTF8String:"c"]];
    looked("set", dictionary);
    [dictionary setObject:@"4" forKey:[NSString stringWithUTF8String:"a"]];
    looked("replaced", dictionary);
    [dictionary removeObjectForKey:[NSString stringWithUTF8String:"b"]];
    [dictionary removeObjectForKey:@"z"];
    looked("removed", dictionary);
    dictionary[@"c"] = 0;
    looked("unset", dictionary);
    [dictionary removeAllObjects];
    looked("cleared", dictionary);
    looked("one", [NSDictionary dictionaryWithObject:@"5" forKey:@"b"]);

    printf("holding\n");
    Noted *noted = [[Noted alloc] init];
    [made addObject:noted];
    [(id)noted release];
    printf("released by us\n");
    [made removeAllObjects];
    printf("removed from the array\n");
    objc_autoreleasePoolPop(pool);
    return 0;
}

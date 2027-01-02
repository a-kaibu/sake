// The order in which +load runs before main, for classes and categories, and initWithCapacity: on the mutable
// collections. Declares what it uses; needs no SDK header.
typedef unsigned long NSUInteger;

__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
+ (instancetype)alloc;
@end
@interface NSMutableArray : NSObject
- (instancetype)initWithCapacity:(NSUInteger)capacity;
- (void)addObject:(id)object;
- (NSUInteger)count;
@end
@interface NSMutableDictionary : NSObject
- (instancetype)initWithCapacity:(NSUInteger)capacity;
- (void)setObject:(id)object forKey:(id)key;
- (NSUInteger)count;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static int count;

@interface Lower : NSObject
@end
@interface Upper : Lower
@end
@interface Other : NSObject
@end
@interface Quiet : NSObject
@end

// (the subclass is written first, so that the order does not follow the source)
@implementation Upper
+ (void)load { printf("load Upper %d\n", ++count); }
@end
@implementation Lower
+ (void)load { printf("load Lower %d\n", ++count); }
@end
@implementation Other
+ (void)load { printf("load Other %d\n", ++count); }
@end
@implementation Quiet
+ (void)initialize { printf("initialize Quiet\n"); }
@end

@interface Quiet (Added)
@end
@implementation Quiet (Added)
+ (void)load { printf("load Quiet(Added) %d\n", ++count); }
@end

int main(int argc, char **argv) {
    printf("main %d %d\n", count, argc);
    void *pool = objc_autoreleasePoolPush();
    NSMutableArray *array = [[NSMutableArray alloc] initWithCapacity:4];
    [array addObject:array == 0 ? 0 : (id)@"a"];
    NSMutableDictionary *dictionary = [[NSMutableDictionary alloc] initWithCapacity:0];
    [dictionary setObject:@"a" forKey:@"b"];
    printf("counts %lu %lu\n", [array count], [dictionary count]);
    objc_autoreleasePoolPop(pool);
    return 0;
}

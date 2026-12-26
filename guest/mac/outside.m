// 自前の Foundation の外の使い方: 文字列の長さを越える番号。macOS は NSRangeException で終わる。
typedef unsigned long NSUInteger;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end
@interface NSString : NSObject
- (unsigned short)characterAtIndex:(NSUInteger)index;
@end

int main(void) {
    return [@"ab" characterAtIndex:2];
}

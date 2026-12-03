# ZXing 内部通过类名反射实例化 Reader/Writer，保留其类与方法。
-keep class com.google.zxing.** { *; }
-dontwarn com.google.zxing.**
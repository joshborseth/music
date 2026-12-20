# Keep kotlinx.serialization generated serializers and companions
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class app.music.android.protocol.**$$serializer { *; }
-keepclassmembers class app.music.android.protocol.** {
    *** Companion;
}
-keepclasseswithmembers class app.music.android.protocol.** {
    kotlinx.serialization.KSerializer serializer(...);
}

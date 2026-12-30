# Keep kotlinx.serialization DTOs and Concentus Opus classes intact when minifying.
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** { *** Companion; }
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class ru.vnutrset.android.data.**$$serializer { *; }
-keep class io.github.jaredmdobson.concentus.** { *; }

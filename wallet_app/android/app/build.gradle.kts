import groovy.json.JsonOutput
import org.gradle.kotlin.dsl.android
import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import java.util.Base64
import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

fun loadProperties(name: String): Map<String, String> {
    val file = rootProject.file(name)
    return if (file.exists()) {
        val props = Properties()
        file.inputStream().use { props.load(it) }
        // Cast to String (Properties predates generics, but key and value are always String)
        props.map { it.key as String to it.value as String }.toMap()
    } else {
        emptyMap()
    }
}

// Sentry dart-defines are raw strings, while buildConfigField expects a Java/Kotlin source literal.
// Escape them here so quotes, backslashes, or line breaks cannot break generated BuildConfig code.
fun String.asBuildConfigString(): String = JsonOutput.toJson(this)

val keystoreProperties = loadProperties("key.properties")
val signingConfigName = if (keystoreProperties["storeFile"] != null) "release" else "debug"

val dartEnvironmentVariables = if (project.hasProperty("dart-defines")) {
    project.property("dart-defines").let { defines ->
        check(defines is String) { "dart-defines should be String" }
        defines.split(",").associate { entry ->
            val pair =
                Base64.getDecoder().decode(entry).toString(Charsets.UTF_8).split("=", limit = 2)
            check(pair.size == 2) { "Got dart define without =" }
            pair[0] to pair[1]
        }
    }
} else {
    mapOf()
}

fun Map<String, String>.nonEmptyDartDefine(key: String): String? =
    this[key]?.takeIf { it.isNotEmpty() }

val sentryDsn = dartEnvironmentVariables.nonEmptyDartDefine("SENTRY_DSN")
val sentryEnvironment = dartEnvironmentVariables.nonEmptyDartDefine("SENTRY_ENVIRONMENT")
val sentryRelease = dartEnvironmentVariables.nonEmptyDartDefine("SENTRY_RELEASE")
val allowReleaseLogs = dartEnvironmentVariables.nonEmptyDartDefine("ALLOW_RELEASE_LOGS")

check(sentryDsn == null || sentryEnvironment != null) {
    "SENTRY_ENVIRONMENT must be set when SENTRY_DSN is set"
}

check(allowReleaseLogs == null || allowReleaseLogs == "true" || allowReleaseLogs == "false") {
    "ALLOW_RELEASE_LOGS must be 'true' or 'false'"
}

val ndkTargets = System.getenv("ANDROID_NDK_TARGETS")?.split(' ')
    ?: listOf("armeabi-v7a", "arm64-v8a", "x86_64")

class ULIntentFilter(
    val autoVerify: Boolean,
    val host: String,
    val pathPrefix: String,
    val scheme: String,
)

// Universal / deep links config
val ulIntentFilter =
    dartEnvironmentVariables["UL_HOSTNAME"]?.takeIf { it.isNotEmpty() }?.let { ulHostname ->
        ULIntentFilter(
            autoVerify = true,
            host = ulHostname,
            pathPrefix = "/deeplink",
            scheme = "https"
        )
    } ?: ULIntentFilter(
        autoVerify = false,
        host = "*",
        pathPrefix = "",
        scheme = "walletdebuginteraction"
    )

android {
    namespace = "nl.rijksoverheid.edi.wallet"
    compileSdk = 36
    // Use NDK r29 RC 1 because root_jailbreak_sniffer uses it.
    ndkVersion = "29.0.14033849"

    // Note: When using flutter >= 3.27.1 with Java 21, you will see the
    // following (harmless) warnings:
    //
    //   warning: [options] source value 8 is obsolete and will be removed in a future release
    //   warning: [options] target value 8 is obsolete and will be removed in a future release
    //
    // This will be fixed in a future flutter version, see:
    // https://github.com/flutter/flutter/issues/156111
    //
    // The above warnings are not due to these jvmTarget, sourceCompatibility,
    // and targetCompatibility options, but due to the flutter gradle plugin.
    // When the above-linked issue is merged and released, the above warnings
    // should disappear.
    compileOptions {
        isCoreLibraryDesugaringEnabled = true

        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }

    packaging {
        // Exclude the platform_support.so files that are added by the
        // platform_support module, as this code is also in libwallet_core.so
        jniLibs {
            excludes += "**/libplatform_support.so"
        }
    }

    defaultConfig {
        applicationId = System.getenv("APPLICATION_ID") ?: "nl.ictu.edi.wallet.latest"
        // You can update the following values to match your application needs.
        // For more information, see: https://docs.flutter.dev/deployment/android#reviewing-the-build-configuration.
        minSdk = 29
        targetSdk = 36
        versionCode = flutter.versionCode
        versionName = flutter.versionName

        buildConfigField("String", "SENTRY_DSN", (sentryDsn ?: "").asBuildConfigString())
        buildConfigField("String", "SENTRY_ENVIRONMENT", (sentryEnvironment ?: "").asBuildConfigString())
        buildConfigField("String", "SENTRY_RELEASE", (sentryRelease ?: "").asBuildConfigString())

        multiDexEnabled = true

        manifestPlaceholders["appName"] = System.getenv("APP_NAME") ?: "NL Wallet"

        // Set universal & deep links intent-filter placeholders
        manifestPlaceholders["ulIntentFilterAutoVerify"] = ulIntentFilter.autoVerify
        manifestPlaceholders["ulIntentFilterHost"] = ulIntentFilter.host
        manifestPlaceholders["ulIntentFilterPathPrefix"] = ulIntentFilter.pathPrefix
        manifestPlaceholders["ulIntentFilterScheme"] = ulIntentFilter.scheme
    }

    signingConfigs {
        create("release") {
            keyAlias = keystoreProperties["keyAlias"]
            keyPassword = keystoreProperties["keyPassword"]
            storeFile = keystoreProperties["storeFile"]?.let { file("../$it") }
            storePassword = keystoreProperties["storePassword"]
        }
    }

    buildFeatures {
        buildConfig = true
    }

    // Debug and Profile builds use release keys if they're available, auto-available debug keys if not.
    // Release build needs release keys (i.e., wallet_app/android/key.properties, wallet_app/android/keystore/local-keystore.jks).
    buildTypes {
        debug {
            signingConfig = signingConfigs.getByName(signingConfigName)
            ndk {
                abiFilters += ndkTargets
            }
        }
        getByName("profile") {
            signingConfig = signingConfigs.getByName(signingConfigName)
            ndk {
                abiFilters += ndkTargets
            }
        }
        release {
            // Only allow release signing for release or unsigned
            signingConfig =
                signingConfigName.takeIf { it == "release" }?.let { signingConfigs.getByName(it) }
            isMinifyEnabled = true
            proguardFiles += listOf(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                file("proguard-rules.pro")
            )
            ndk {
                abiFilters += ndkTargets
            }
        }
    }
}

androidComponents {
    onVariants(selector().withBuildType("debug")) { variant ->
        val devenv = file("src/devenv")
        if (devenv.resolve("res/raw/devenv_static_ca.pem").exists()) {
            variant.sources.res?.addStaticSourceDirectory(devenv.resolve("res").path)
            variant.sources.manifests.addStaticManifestFile(devenv.resolve("AndroidManifest.xml").path)
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_11
        freeCompilerArgs = listOf("-Xstring-concat=inline")
    }
}

flutter {
    source = "../.."
}

dependencies {
    implementation("net.java.dev.jna:jna:5.17.0@aar") // Java Native Access
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")
    implementation("io.sentry:sentry-android:8.43.0") // Also a transitive dependency from sentry_flutter, change both when upgrading
    implementation(project(path = ":platform_support"))

    constraints {
        // Transitive dependency of video_player_android through media3, which still requires 33.3.1-android
        implementation("com.google.guava:guava:33.8.0-android") {
            because("Guava before 33.7.2 is affected by CVE-2026-102554")
        }
    }
}

// Target directory for the Rust library files
val jniTargetDir = android.sourceSets.getByName("main").jniLibs.srcDirs.first()

// Register tasks to build the Rust code and copy the resulting library files
enum class BuildMode { Debug, Profile, Release }
data class BuildOptions(
    val args: List<String> = emptyList(),
    val environment: Map<String, String> = emptyMap()
)

val sentryRustSymbolicationEnvironment = mapOf(
    // Keep release artifacts optimized, but retain line tables in the CI-only
    // debug files uploaded to Sentry. The packaged app should still be stripped
    // by the Android build pipeline.
    "CARGO_PROFILE_RELEASE_DEBUG" to "line-tables-only",
    "CARGO_PROFILE_RELEASE_STRIP" to "none",
)

mapOf(
    BuildMode.Debug to BuildOptions(),
    BuildMode.Profile to BuildOptions(
        args = listOf("--locked", "--release"),
        environment = sentryRustSymbolicationEnvironment
    ),
    BuildMode.Release to BuildOptions(
        args = listOf("--locked", "--release"),
        environment = sentryRustSymbolicationEnvironment
    ),
).forEach { (buildMode, options) ->
    tasks.register<Exec>("cargoBuildNativeLibrary${buildMode}") {
        workingDir("../../../wallet_core")

        // Build the Rust code (wallet_core)
        executable = "cargo"
        args("ndk")
        args(ndkTargets.flatMap { listOf("-t", it) })
        args("-o", jniTargetDir)
        args("build", "-p", "flutter_api")
        args(options.args)
        options.environment.forEach { (key, value) ->
            environment(key, value)
        }
        if (dartEnvironmentVariables["ALLOW_INSECURE_URL"] == "true") {
            args("--features", "wallet/allow_insecure_url")
        }
        mapOf(
            "SENTRY_DSN" to sentryDsn,
            "SENTRY_ENVIRONMENT" to sentryEnvironment,
            "SENTRY_RELEASE" to sentryRelease,
            "ALLOW_RELEASE_LOGS" to allowReleaseLogs,
        ).forEach { (key, value) ->
            value?.let { environment(key, it) }
        }
    }
    tasks.named { it == "merge${buildMode}NativeLibs" }.configureEach {
        dependsOn("cargoBuildNativeLibrary${buildMode}")
    }
}

tasks.register<Delete>("cleanJni") {
    delete(jniTargetDir)
    doFirst {
        logger.quiet("Clean $jniTargetDir")
    }
}

tasks.named("clean") {
    dependsOn("cleanJni")
}

tasks.withType<org.jetbrains.kotlin.gradle.tasks.KotlinJvmCompile>().configureEach {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_11)
    }
}

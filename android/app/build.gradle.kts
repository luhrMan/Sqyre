import java.util.Properties

plugins {
    id("com.android.application")
}

// RELEASE_VERSION (CI), else the workspace version in Cargo.toml marked -dev.
val sqyreVersion = System.getenv("RELEASE_VERSION")?.takeIf { it.isNotBlank() }
    ?: Regex("(?m)^version = \"(.+)\"$")
        .find(rootDir.resolveSibling("Cargo.toml").readText())!!
        .groupValues[1] + "-dev"

android {
    namespace = "com.sqyre.app"
    compileSdk = 35
    // Same NDK cargo-ndk links with; AGP needs it to strip debug info from libsqyre_app.so.
    System.getenv("ANDROID_NDK_HOME")?.let { ndk ->
        ndkPath = ndk
        ndkVersion = Properties()
            .apply { file("$ndk/source.properties").inputStream().use { load(it) } }
            .getProperty("Pkg.Revision")
    }

    // CI signs the release build (SQYRE_ANDROID_* secrets in .github/workflows/main.yml);
    // without these vars `assembleRelease` stays unsigned, as before.
    val releaseKeystore = System.getenv("ANDROID_KEYSTORE_FILE")

    defaultConfig {
        applicationId = "com.sqyre.app"
        // The native library `SqyreBridge` dlopens.
        buildConfigField("String", "NATIVE_LIB", "\"sqyre_app\"")
        minSdk = 29
        targetSdk = 35
        // Android installs only a higher code than the one it has. Releases before
        // 3.0 used their date (20261126), which 3.0.0's 30000000 is above.
        versionCode = sqyreVersion.removeSuffix("-dev").split(".").map { it.toInt() }
            .let { (major, minor, patch) -> major * 10_000_000 + minor * 10_000 + patch }
        versionName = sqyreVersion
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ANDROID_KEYSTORE_ALIAS")
                keyPassword = System.getenv("ANDROID_KEYSTORE_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            if (releaseKeystore != null) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // Built-in Kotlin (AGP 9) defaults jvmTarget to compileOptions.targetCompatibility.
    // cargo-ndk writes the library into app/src/main/jniLibs/<abi>/libsqyre_app.so
    // via scripts/android/build-apk.sh.
}

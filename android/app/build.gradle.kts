import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

android {
    namespace = "io.github.webhookstudios.glint"
    compileSdk = 36
    buildToolsVersion = "36.0.0"

    defaultConfig {
        applicationId = "io.github.webhookstudios.glint"
        // 29: pictures are saved through MediaStore with a folder of their own, no storage permission.
        minSdk = 29
        targetSdk = 36
        versionCode = 100
        versionName = "1.0.0"
    }
    // One APK per chip type: the picture engine is large, and a phone needs only its own copy.
    splits {
        abi {
            isEnable = true
            reset()
            include("arm64-v8a", "x86_64")
            isUniversalApk = false
        }
    }
    // The key every published version is signed with. It stays outside the project: see the README.
    val key = file(System.getenv("ANDROID_RELEASE_KEY") ?: "${System.getProperty("user.home")}/.config/webhookstudios/android-release.properties")
    if (key.exists()) signingConfigs.create("release") {
        val p = Properties().apply { key.inputStream().use(::load) }
        storeFile = file(p.getProperty("storeFile"))
        storePassword = p.getProperty("storePassword")
        keyAlias = p.getProperty("keyAlias")
        keyPassword = p.getProperty("keyPassword")
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without the release key (anyone building it for themselves), it's signed for trying out.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
    buildFeatures { compose = true; buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging { resources.excludes += "/META-INF/{AL2.0,LGPL2.1}" }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
        optIn.addAll(
            "androidx.compose.material3.ExperimentalMaterial3Api",
            "androidx.compose.foundation.ExperimentalFoundationApi",
            "androidx.compose.foundation.layout.ExperimentalLayoutApi",
            "androidx.compose.ui.text.ExperimentalTextApi",
        )
    }
}

// Glint's picture engine in Rust, built for phones and the emulator before the app is put together.
val rust = tasks.register<Exec>("rust") {
    workingDir = rootDir
    commandLine("sh", "rust/build.sh")
    inputs.files(
        fileTree("$rootDir/rust") { include("src/**", "Cargo.*", "build.sh") },
        fileTree("$rootDir/../crates/glint-core") { include("src/**", "Cargo.toml") },
        file("$rootDir/../crates/sedge-kit/assets/themes.json"),
    )
    outputs.dir("src/main/jniLibs")
}
tasks.named("preBuild") { dependsOn(rust) }

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.06.01"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.compose.material3:material3:1.4.0")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.core:core-ktx:1.18.0")
    implementation("androidx.core:core-splashscreen:1.0.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.exifinterface:exifinterface:1.4.1")

    implementation("io.coil-kt.coil3:coil-compose:3.5.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.11.0")
}

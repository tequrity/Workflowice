import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

val appVersion: String = rootProject.file("../../../VERSION").readText().trim()

// The signing key is only in the secrets/ folder outside git. ./Workflowice.sh android build passes the path to the
// properties file in WF_ANDROID_SIGNING; without it the release build isn't signed and fails. The file may be temporary
// (e.g. in $XDG_RUNTIME_DIR) and exist only for the duration of the build.
val signingProps = Properties().apply {
    System.getenv("WF_ANDROID_SIGNING")?.let { path ->
        val f = file(path)
        if (f.exists()) f.inputStream().use { load(it) }
    }
}

android {
    compileSdk = 37
    namespace = "org.workflowice.Workflowice"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "org.workflowice.Workflowice"
        // Android 9+: older WebViews can't handle the modern UI.
        minSdk = 28
        targetSdk = 37
        // The version comes from the single source, the VERSION file at the root. The build number grows along with
        // semver: 0.42.0 → 42000, 1.2.3 → 1002003, so a new version always installs over the old one.
        versionName = appVersion
        versionCode = appVersion.split(".").map { it.toInt() }.let { (ma, mi, pa) -> ma * 1_000_000 + mi * 1_000 + pa }
    }
    signingConfigs {
        if (signingProps.getProperty("storeFile") != null) {
            create("release") {
                storeFile = file(signingProps.getProperty("storeFile"))
                storePassword = signingProps.getProperty("storePassword")
                keyAlias = signingProps.getProperty("keyAlias")
                keyPassword = signingProps.getProperty("keyPassword")
                storeType = "PKCS12"
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            signingConfigs.findByName("release")?.let { signingConfig = it }
            // Only for ./Workflowice.sh android test: a release (R8-optimized) build signed with a test key, which the
            // check can attach to. It never goes into builds/, and the public APK is checked for that.
            if (System.getenv("WF_ANDROID_RELEASE_TEST") == "1") {
                isDebuggable = true
                signingConfig = signingConfigs.getByName("debug")
            }
            optimization {
               enable = true
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

rust {
    rootDirRel = "../../../"
}

// The APK is redistributable under the AGPL only without proprietary code. Google's closed libraries usually arrive
// unnoticed, through a plugin's own dependencies, so the build stops as soon as any of them is requested.
val proprietaryGroups = listOf("com.google.android.gms", "com.google.mlkit", "com.google.firebase", "com.google.android.datatransport")
configurations.configureEach {
    resolutionStrategy.eachDependency {
        if (requested.group in proprietaryGroups) throw GradleException("Proprietary dependency: ${requested.group}:${requested.name}")
    }
}

// app/gradle.lockfile lists the exact libraries of the release APK. scripts/notices.mjs checks their licenses, and the
// build fails if the list is out of date. After changing a dependency: ./gradlew :app:dependencies --write-locks
// --configuration universalReleaseRuntimeClasspath, then ./Workflowice.sh check-licenses --update.
configurations.matching { it.name == "universalReleaseRuntimeClasspath" }.configureEach {
    resolutionStrategy.activateDependencyLocking()
}
dependencyLocking {
    lockMode = LockMode.STRICT
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    // Confirming the person's presence (PresencePlugin.kt); the same version as in Tauri's biometric plugin.
    implementation("androidx.biometric:biometric:1.1.0")
    // QR scanning: CameraX delivers the frames, ZXing decodes them. Both are Apache-2.0.
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-lifecycle:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("com.google.zxing:core:3.5.4")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))

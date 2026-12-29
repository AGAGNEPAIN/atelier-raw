plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Une seule version pour le Mac et le téléphone : celle de Cargo.toml.
val appVersion = rootProject.file("../Cargo.toml").readLines()
    .first { it.startsWith("version = ") }.substringAfter('"').substringBefore('"')
val (major, minor, patch) = appVersion.split('.').map { it.toInt() }

android {
    namespace = "app.xrawlab"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }

    defaultConfig {
        applicationId = "app.xrawlab"
        minSdk = 29
        targetSdk = 36
        versionCode = major * 10000 + minor * 100 + patch
        versionName = appVersion
        ndk { abiFilters += "arm64-v8a" }
    }

    buildTypes {
        // Signé avec la clé du poste (~/.android/debug.keystore). La CI y met la
        // même, pour qu'une version publiée remplace celle déjà installée.
        release { signingConfig = signingConfigs.getByName("debug") }
    }

    buildFeatures { compose = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    val compose = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(compose)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.activity:activity-compose:1.13.1")
    // La détection du sujet des calques.
    implementation("com.google.android.gms:play-services-mlkit-subject-segmentation:16.0.0-beta1")
}

// A biblioteca Android do plugin `seele-celular`: o serviço da chamada.
plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "tech.datadev.seele.celular"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.9.0")
    implementation("androidx.appcompat:appcompat:1.6.0")
    implementation(project(":tauri-android"))
    // A metade Kotlin do `rustls-platform-verifier` (o verificador de
    // certificados do Rust): o repositório maven vem no próprio crate, e o
    // `gen/android/build.gradle.kts` o acha pelo `cargo metadata`.
    implementation("rustls:rustls-platform-verifier:0.1.1")
}

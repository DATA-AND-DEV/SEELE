import java.util.Properties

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

// A assinatura de release do SEELE. A chave mora FORA do repositório: quem a
// cria é o dono, com `apps/seele-app/celular/criar-chave-android.sh`, em
// ~/.seele-android (ou no caminho de $SEELE_ANDROID_ASSINATURA). Sem ela, o
// release sai sem assinatura; o de depuração usa a chave de depuração do Android.
val assinatura = Properties().apply {
    val arquivo = file(
        System.getenv("SEELE_ANDROID_ASSINATURA")
            ?: "${System.getProperty("user.home")}/.seele-android/keystore.properties"
    )
    if (arquivo.exists()) {
        arquivo.inputStream().use { load(it) }
    }
}

android {
    if (assinatura.getProperty("storeFile") != null) {
        signingConfigs {
            create("release") {
                storeFile = file(assinatura.getProperty("storeFile"))
                keyAlias = assinatura.getProperty("keyAlias")
                storePassword = assinatura.getProperty("password")
                keyPassword = assinatura.getProperty("password")
            }
        }
    }
    compileSdk = 36
    namespace = "tech.datadev.seele"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "tech.datadev.seele"
        minSdk = 26
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            signingConfigs.findByName("release")?.let { signingConfig = it }
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")
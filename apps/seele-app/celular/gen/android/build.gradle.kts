buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:8.11.0")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:1.9.25")
    }
}

// **O repositório maven do `rustls-platform-verifier-android`**, que vem
// dentro do próprio crate: a metade Kotlin do verificador de certificados do
// Rust (`plugin/src/jni_inicio.rs`). O caminho é o do crate no registro do
// cargo desta máquina, e quem o diz é o `cargo metadata`, como manda o
// LEIA-ME do crate.
fun mavenDoVerificadorRustls(): File {
    val saida = providers.exec {
        commandLine(
            "cargo", "metadata", "--format-version", "1",
            "--filter-platform", "aarch64-linux-android",
            "--manifest-path", file("../../Cargo.toml").absolutePath,
        )
    }.standardOutput.asText.get()
    val raiz = groovy.json.JsonSlurper().parseText(saida) as Map<*, *>
    val pacote = (raiz["packages"] as List<*>)
        .map { it as Map<*, *> }
        .first { it["name"] == "rustls-platform-verifier-android" }
    return File(File(pacote["manifest_path"] as String).parentFile, "maven")
}

val repositorioDoVerificador = mavenDoVerificadorRustls()

allprojects {
    repositories {
        google()
        mavenCentral()
        maven {
            url = uri(repositorioDoVerificador)
            metadataSources.artifact()
        }
    }
}

tasks.register("clean").configure {
    delete("build")
}


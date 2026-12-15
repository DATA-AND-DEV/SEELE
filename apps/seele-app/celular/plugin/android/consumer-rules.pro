# O Tauri acha o plugin e o serviço por nome: o R8 não pode renomeá-los.
-keep class tech.datadev.seele.celular.** { *; }

# O verificador de certificados do Rust chama estas classes pelo JNI, por nome:
# o R8 não vê o uso e as apagaria do .apk de release.
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }

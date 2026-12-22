import com.android.build.api.dsl.ApplicationExtension

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The dashboard app (DASHBOARD.md). It has the launcher's version and signing
// key: the launcher gives its settings only to an app with its own signature.
evaluationDependsOn(":app")
val launcher = project(":app").extensions.getByType<ApplicationExtension>()

android {
    namespace = "ai.rusttv.dashboard"
    compileSdk = 34

    // The network, weather and alarm code that the launcher also has.
    sourceSets["main"].java.srcDir("../shared/src")
    sourceSets["main"].assets.srcDir(layout.buildDirectory.dir("notices"))

    defaultConfig {
        applicationId = "ai.rusttv.dashboard"
        minSdk = launcher.defaultConfig.minSdk
        targetSdk = 34
        versionCode = launcher.defaultConfig.versionCode
        versionName = launcher.defaultConfig.versionName
    }

    signingConfigs {
        launcher.signingConfigs.findByName("release")?.let { key ->
            create("release") {
                storeFile = key.storeFile
                storePassword = key.storePassword
                keyAlias = key.keyAlias
                keyPassword = key.keyPassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = launcher.buildTypes.getByName("release").signingConfig
                ?.let { signingConfigs.getByName(it.name) }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
}

// The same notices as in the launcher's APK (scripts/licenses.sh).
val copyNotices = tasks.register<Copy>("copyThirdPartyNotices") {
    val notices = rootProject.file("../THIRD_PARTY_NOTICES.txt")
    doFirst {
        if (!notices.isFile) throw GradleException("$notices is missing: run scripts/licenses.sh first")
    }
    from(notices)
    into(layout.buildDirectory.dir("notices/licenses"))
}
tasks.named("preBuild") { dependsOn(copyNotices) }

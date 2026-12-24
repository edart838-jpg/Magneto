plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "fr.magneto.local"
    compileSdk = 35

    defaultConfig {
        applicationId = "fr.magneto.local"
        minSdk = 29
        targetSdk = 35
        versionCode = 1
        versionName = "1.0.0"
        ndk { abiFilters += "arm64-v8a" }
    }

    // Deux applications, installables côte à côte.
    flavorDimensions += "edition"
    productFlavors {
        create("advanced") {
            dimension = "edition"
            buildConfigField("boolean", "PRECISE", "false")
        }
        create("pro") {
            dimension = "edition"
            applicationIdSuffix = ".pro"
            buildConfigField("boolean", "PRECISE", "true")
        }
    }

    signingConfigs {
        // Clé personnelle si elle est fournie, sinon la clé de test d'Android.
        val store = System.getenv("MAGNETO_KEYSTORE")
        if (!store.isNullOrEmpty()) create("perso") {
            storeFile = file(store)
            storePassword = System.getenv("MAGNETO_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("MAGNETO_KEY_ALIAS")
            keyPassword = System.getenv("MAGNETO_KEYSTORE_PASSWORD")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("perso") ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    // Les modèles sont déjà compacts : les laisser tels quels accélère leur lecture.
    androidResources { noCompress += listOf("onnx") }
    lint { disable += "MissingQuantity" }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(libs.core.ktx)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.session)
    implementation(libs.coroutines.android)
}

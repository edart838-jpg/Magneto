package fr.magneto.local.engine

/** Les quatre fonctions du moteur Rust (`rust/ffi`). */
internal object Native {
    init { System.loadLibrary("magneto") }

    external fun open(dir: String): Long
    external fun call(handle: Long, request: String): String
    external fun pushPcm(handle: Long, pcm: ShortArray, length: Int)
    external fun pushAac(handle: Long, frame: ByteArray, length: Int)
}

package com.kray7erld.tide07.vpn

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class AndroidKeystoreSecretStore(context: Context) {
    private val directory = File(context.noBackupFilesDir, "secrets")
    private val alias = "tide07_secret_store_v1"
    private val secret by lazy {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        store.getKey(alias, null) as SecretKey? ?: KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
            init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
            generateKey()
        }
    }

    private inline fun <T> guarded(key: String, fallback: T, block: (File) -> T): T = try {
        block(File(directory, key.toByteArray().sha256()))
    } catch (t: Throwable) {
        Log.e("TideSecrets", "Storage failure: ${t.javaClass.simpleName}")
        fallback
    }

    @Synchronized
    fun getSecret(key: String): String? = guarded(key, null) { file ->
        if (!file.exists()) return@guarded null
        val bytes = file.readBytes()
        require(bytes.size >= 29 && bytes[0] == 1.toByte())
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, secret, GCMParameterSpec(128, bytes, 1, 12))
        cipher.updateAAD(key.toByteArray())
        cipher.doFinal(bytes, 13, bytes.size - 13).decodeToString()
    }

    @Synchronized
    fun setSecret(key: String, value: String): Boolean = guarded(key, false) { file ->
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, secret)
        cipher.updateAAD(key.toByteArray())
        val encrypted = cipher.doFinal(value.toByteArray())
        require(cipher.iv.size == 12)
        file.atomicWrite {
            it.write(1)
            it.write(cipher.iv)
            it.write(encrypted)
        }
        true
    }

    @Synchronized
    fun deleteSecret(key: String): Boolean = guarded(key, false) {
        java.nio.file.Files.deleteIfExists(it.toPath())
        true
    }
}

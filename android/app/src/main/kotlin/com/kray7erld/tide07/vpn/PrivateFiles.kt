package com.kray7erld.tide07.vpn

import java.io.File
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest

internal fun File.atomicWrite(write: (FileOutputStream) -> Unit) {
    val directory = requireNotNull(parentFile)
    check(directory.isDirectory || directory.mkdirs())
    val temp = File.createTempFile("tide-", ".tmp", directory)
    try {
        FileOutputStream(temp).use {
            write(it)
            it.fd.sync()
        }
        Files.move(temp.toPath(), toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    } finally {
        temp.delete()
    }
}

private fun ByteArray.hex() = joinToString("") { "%02x".format(it) }

internal fun ByteArray.sha256(): String = MessageDigest.getInstance("SHA-256").digest(this).hex()

internal fun File.sha256(): String {
    val digest = MessageDigest.getInstance("SHA-256")
    inputStream().use { input ->
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            digest.update(buffer, 0, count)
        }
    }
    return digest.digest().hex()
}

package com.kray7erld.tide07.vpn

import android.content.Context
import android.util.Log
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import org.json.JSONObject

internal object GeoAssetSeeder {
    // Rust can replace the files independently. Only upgrade a known, unchanged seed.
    fun shouldSeed(exists: Boolean, bundled: Long?, installed: Long?, unchanged: Boolean): Boolean =
        !exists || (unchanged && bundled != null && installed != null && bundled > installed)

    internal fun copyVerified(input: InputStream, output: OutputStream, spec: JSONObject?): String {
        val digest = MessageDigest.getInstance("SHA-256")
        val buffer = ByteArray(64 * 1024)
        var bytes = 0L
        while (true) {
            val count = input.read(buffer)
            if (count < 0) break
            digest.update(buffer, 0, count)
            output.write(buffer, 0, count)
            bytes += count
        }
        val hash = digest.digest().joinToString("") { "%02x".format(it) }
        check(bytes > 0) { "empty asset" }
        if (spec != null && spec.has("sizeBytes")) {
            check(spec.get("sizeBytes").toString().toLongOrNull() == bytes) { "size mismatch" }
        }
        if (spec != null && spec.has("sha256")) {
            check(hash.equals(spec.getString("sha256"), ignoreCase = true)) { "SHA-256 mismatch" }
        }
        return hash
    }

    fun seedIfNeeded(context: Context, concordHome: File) {
        val assets = context.assets
        val names = runCatching { assets.list("geo")?.toSet() }.getOrNull() ?: return
        if (names.isEmpty()) return
        val manifest = if ("manifest.json" !in names) null else runCatching {
            assets.open("geo/manifest.json").bufferedReader().use { JSONObject(it.readText()) }
        }.getOrElse {
            Log.w("TideGeo", "Invalid geo manifest", it)
            return
        }
        val state = File(concordHome, "geo_state.json")
        val externalVersion = runCatching { JSONObject(state.readText()).getLong("version") }.getOrNull()
        for (name in listOf("Country.mmdb", "GeoSite.dat")) {
            if (name !in names) continue
            runCatching {
                val file = File(concordHome, name)
                val marker = File(concordHome, ".$name.seed")
                val previous = runCatching { JSONObject(marker.readText()) }.getOrNull()
                val files = manifest?.optJSONObject("files") ?: manifest
                val spec = if (files != null && files.has(name)) files.getJSONObject(name) else files
                val version = spec?.get("version")?.toString()?.toLong()?.also { check(it >= 0) }
                val exists = file.length() > 0
                val known = previous?.optLong("version", -1)?.takeIf { it >= 0 }
                val installed = listOfNotNull(known, externalVersion).maxOrNull()
                if (!shouldSeed(exists, version, installed, true)) return@runCatching
                val unchanged = exists && known != null && version != null &&
                    (!state.exists() || (externalVersion != null && state.lastModified() <= marker.lastModified())) &&
                    file.lastModified() <= marker.lastModified() &&
                    previous?.optString("sha256") == file.sha256()
                if (!shouldSeed(exists, version, installed, unchanged)) return@runCatching
                var hash = ""
                file.atomicWrite { output ->
                    hash = assets.open("geo/$name").use { copyVerified(it, output, spec) }
                }
                val stamp = JSONObject().put("version", version).put("sha256", hash)
                marker.atomicWrite { it.write(stamp.toString().toByteArray()) }
            }.onFailure { Log.w("TideGeo", "Cannot install $name", it) }
        }
    }
}

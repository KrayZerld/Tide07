package com.kray7erld.tide07.vpn

import android.content.Context
import android.util.Log
import java.io.File
import org.json.JSONObject

internal object GeoAssetSeeder {
    // Rust can replace the files independently. Only upgrade a known, unchanged seed.
    fun shouldSeed(exists: Boolean, bundled: Long?, installed: Long?, unchanged: Boolean): Boolean =
        !exists || (unchanged && bundled != null && installed != null && bundled > installed)

    fun seedIfNeeded(context: Context, concordHome: File) {
        val assets = context.assets
        val names = runCatching { assets.list("geo")?.toSet() }.getOrNull() ?: return
        if (names.isEmpty()) return
        val manifest = runCatching {
            assets.open("geo/manifest.json").bufferedReader().use { JSONObject(it.readText()) }
        }.getOrNull()
        val state = File(concordHome, "geo_state.json")
        val externalVersion = runCatching { JSONObject(state.readText()).getLong("version") }.getOrNull()
        for (name in listOf("Country.mmdb", "GeoSite.dat")) {
            if (name !in names) continue
            runCatching {
                val file = File(concordHome, name)
                val marker = File(concordHome, ".$name.seed")
                val previous = runCatching { JSONObject(marker.readText()) }.getOrNull()
                val version = (manifest?.optJSONObject(name) ?: manifest)?.optLong("version", -1)
                    ?.takeIf { it >= 0 }
                val exists = file.length() > 0
                val known = previous?.optLong("version", -1)?.takeIf { it >= 0 }
                val installed = listOfNotNull(known, externalVersion).maxOrNull()
                val unchanged = exists && known != null && version != null &&
                    (!state.exists() || (externalVersion != null && state.lastModified() <= marker.lastModified())) &&
                    file.lastModified() <= marker.lastModified() &&
                    previous?.optString("sha256") == file.sha256()
                if (!shouldSeed(exists, version, installed, unchanged)) return@runCatching
                file.atomicWrite { output ->
                    assets.open("geo/$name").use { check(it.copyTo(output) > 0) }
                }
                val stamp = JSONObject().put("version", version).put("sha256", file.sha256())
                marker.atomicWrite { it.write(stamp.toString().toByteArray()) }
            }.onFailure { Log.w("TideGeo", "Cannot install $name") }
        }
    }
}

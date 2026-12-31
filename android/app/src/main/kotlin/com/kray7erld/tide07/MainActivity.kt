package com.kray7erld.tide07

import android.Manifest
import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import com.kray7erld.tide07.ipc.TideControlClient
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : AppCompatActivity() {

    private lateinit var client: TideControlClient
    private lateinit var statusView: TextView
    private lateinit var trafficView: TextView
    private lateinit var profilesContainer: LinearLayout
    private lateinit var urlInput: EditText
    private lateinit var nameInput: EditText
    private lateinit var groupInput: EditText
    private lateinit var nodeInput: EditText
    private lateinit var ipv6Check: CheckBox
    private lateinit var logView: TextView
    private lateinit var logScroll: ScrollView

    private val modeButtons = mutableMapOf<String, Button>()
    private var latestSnapshot: JSONObject? = null
    private var latestDelayRunId: Long? = null
    private var pendingVpnStart = false

    private val vpnPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            if (result.resultCode == RESULT_OK) {
                startVpnWithCurrentPlan()
            } else {
                appendLog("[VPN] User denied VPN authorization")
            }
        }

    private val notificationPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            appendLog("[PERM] POST_NOTIFICATIONS granted=$granted")
            if (pendingVpnStart) {
                pendingVpnStart = false
                proceedVpnPrepare()
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val outerScroll = ScrollView(this).apply {
            setBackgroundColor(BG_CANVAS)
            isFillViewport = true
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(14), dp(36), dp(14), dp(24))
        }
        outerScroll.addView(root)

        // Masthead
        root.addView(TextView(this).apply {
            text = "TIDE / 07  ·  M3 VERIFICATION SHELL"
            setTextColor(TEXT_PRIMARY)
            textSize = 16f
            typeface = Typeface.MONOSPACE
            setPadding(0, 0, 0, dp(10))
        })

        // Status Card
        val statusCard = card()
        statusView = monoText("Connecting to :vpn TideControlService...", TEXT_PRIMARY, 12f)
        trafficView = monoText("TRAFFIC  ↑ 0 B/s   ↓ 0 B/s", ACCENT_CYAN, 12f).apply {
            setPadding(0, dp(6), 0, 0)
        }
        statusCard.addView(statusView)
        statusCard.addView(trafficView)
        root.addView(statusCard, cardLp())

        // Section 1: Core & VPN Lifecycle + Mode
        val vpnCard = card()
        vpnCard.addView(sectionHeader("01  CORE & TUN LIFECYCLE"))
        vpnCard.addView(buttonRow(
            actionButton("Snapshot") { client.getSnapshotJson { report("snapshot", it) } },
            actionButton("Apply") { dispatch("compileAndApply") },
            actionButton("Standby") { client.startStandby { report("startStandby", it) } }
        ))
        vpnCard.addView(buttonRow(
            actionButton("Start VPN", accent = true) { requestVpnStart() },
            actionButton("Stop VPN") { client.stopVpn { report("stopVpn", it) } }
        ))

        ipv6Check = CheckBox(this).apply {
            text = "Enable IPv6 TUN route"
            setTextColor(TEXT_SECONDARY)
            textSize = 12f
            setOnCheckedChangeListener { _, isChecked ->
                dispatch("setIpv6", JSONObject().put("enabled", isChecked))
            }
        }
        vpnCard.addView(ipv6Check)

        val modeRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            setPadding(0, dp(6), 0, 0)
        }
        listOf("rule", "global", "direct").forEachIndexed { idx, mode ->
            val btn = actionButton(mode.uppercase(Locale.US)) {
                dispatch("setMode", JSONObject().put("mode", mode))
            }
            modeButtons[mode] = btn
            val lp = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                if (idx > 0) leftMargin = dp(6)
            }
            modeRow.addView(btn, lp)
        }
        vpnCard.addView(modeRow)
        root.addView(vpnCard, cardLp())

        // Section 2: Subscriptions & Pool
        val subCard = card()
        subCard.addView(sectionHeader("02  SUBSCRIPTIONS (KEYSTORE) & POOL"))
        urlInput = darkInput("https://... subscription URL", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI)
        nameInput = darkInput("Optional profile name", InputType.TYPE_CLASS_TEXT)
        subCard.addView(urlInput, inputLp())
        subCard.addView(nameInput, inputLp())
        subCard.addView(buttonRow(
            actionButton("Paste") { pasteUrlFromClipboard() },
            actionButton("Import", accent = true) { importSubscription() },
            actionButton("Toggle Pool") { togglePoolMode() }
        ))
        subCard.addView(buttonRow(
            actionButton("Refresh Active") { activeProfileId()?.let { dispatch("refreshSubscription", JSONObject().put("id", it)) } ?: appendLog("[SUB] No active profile") },
            actionButton("Delete Active") { activeProfileId()?.let { dispatch("deleteSubscription", JSONObject().put("id", it)) } ?: appendLog("[SUB] No active profile") }
        ))
        profilesContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, dp(6), 0, 0)
        }
        subCard.addView(profilesContainer)
        root.addView(subCard, cardLp())

        // Section 3: Proxies & Delay Test
        val proxyCard = card()
        proxyCard.addView(sectionHeader("03  PROXIES & DELAY TEST"))
        proxyCard.addView(buttonRow(
            actionButton("Get Groups") { fetchProxyGroups() },
            actionButton("Delay Test", accent = true) { startDelayTest() },
            actionButton("Cancel") {
                val payload = JSONObject()
                latestDelayRunId?.let { payload.put("runId", it) }
                dispatch("cancelDelayTest", payload)
            }
        ))
        groupInput = darkInput("Proxy group (e.g. PROXY / AUTO)", InputType.TYPE_CLASS_TEXT)
        nodeInput = darkInput("Node name", InputType.TYPE_CLASS_TEXT)
        proxyCard.addView(groupInput, inputLp())
        proxyCard.addView(nodeInput, inputLp())
        proxyCard.addView(buttonRow(
            actionButton("Select Proxy Node") {
                val g = groupInput.text.toString().trim()
                val n = nodeInput.text.toString().trim()
                if (g.isEmpty() || n.isEmpty()) {
                    appendLog("[PROXY] Enter both group and node name")
                } else {
                    dispatch("selectProxyNode", JSONObject().put("group", g).put("node", n))
                }
            }
        ))
        root.addView(proxyCard, cardLp())

        // Section 4: Diagnostics, Connections, Logs, Geo & Rules
        val diagCard = card()
        diagCard.addView(sectionHeader("04  DIAGNOSTICS · CONNECTIONS · GEO · RULES"))
        diagCard.addView(buttonRow(
            actionButton("Exit IP") { dispatch("probeExitIp") },
            actionButton("Services") { dispatch("probeServices") },
            actionButton("Conns") { dispatch("getConnections", JSONObject().put("offset", 0).put("limit", 20)) },
            actionButton("Close All") { dispatch("closeAllConnections") }
        ))
        diagCard.addView(buttonRow(
            actionButton("Logs") { dispatch("getLogs", JSONObject().put("limit", 30)) },
            actionButton("Geo Status") { dispatch("getGeoStatus") },
            actionButton("Geo Update") { dispatch("checkAndUpdateGeo") },
            actionButton("Rule Test") { toggleSamplePersonalRule() }
        ))
        root.addView(diagCard, cardLp())

        // Section 5: Live Console
        val logCard = card()
        val logHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        logHeader.addView(
            sectionHeader("05  LIVE CONSOLE"),
            LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        )
        logHeader.addView(actionButton("Clear") {
            logView.text = ""
        })
        logCard.addView(logHeader)

        logView = monoText("Connecting to TideControlService...\n", ACCENT_CYAN, 11f)
        logScroll = ScrollView(this).apply {
            setBackgroundColor(BG_CONSOLE)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            addView(logView)
        }
        logCard.addView(
            logScroll,
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(220)).apply {
                topMargin = dp(6)
            }
        )
        root.addView(logCard, cardLp())

        setContentView(outerScroll)

        client = TideControlClient(this) { topic, payload ->
            handleCoreEvent(topic, payload)
        }
        client.connect()
    }

    override fun onDestroy() {
        client.close()
        super.onDestroy()
    }

    private fun handleCoreEvent(topic: String, payload: String) {
        when (topic) {
            "state" -> {
                val snap = runCatching { JSONObject(payload) }.getOrNull() ?: return
                applySnapshot(snap)
                appendLog("[STATE] phase=${snap.optString("phase")} rev=${snap.optLong("revision")} mode=${snap.optJSONObject("settings")?.optString("proxyMode")}")
            }
            "traffic" -> {
                val t = runCatching { JSONObject(payload) }.getOrNull() ?: return
                val up = formatRate(t.optLong("up", t.optLong("upload", 0L)))
                val down = formatRate(t.optLong("down", t.optLong("download", 0L)))
                trafficView.text = "TRAFFIC  ↑ $up   ↓ $down"
            }
            "delay_batch" -> {
                val batch = runCatching { JSONObject(payload) }.getOrNull() ?: return
                val runId = batch.optLong("runId", 0L)
                val items = batch.optJSONArray("items")
                val done = batch.optBoolean("done", false)
                val err = batch.optString("error", "")
                val count = items?.length() ?: 0
                val sample = buildString {
                    if (items != null) {
                        for (i in 0 until minOf(count, 4)) {
                            val item = items.optJSONObject(i) ?: continue
                            if (i > 0) append(", ")
                            append(item.optString("name", item.optString("proxy", "?")))
                            append("=")
                            val delay = item.optInt("delayMs", item.optInt("delay", -1))
                            append(if (delay > 0) "${delay}ms" else "fail")
                        }
                    }
                }
                appendLog("[DELAY] run=$runId items=$count done=$done${if (err.isNotEmpty()) " err=$err" else ""}${if (sample.isNotEmpty()) " [$sample]" else ""}")
                if (done && latestDelayRunId == runId) latestDelayRunId = null
            }
            "error" -> appendLog("[ERROR] ${sanitizeLog(payload)}")
            else -> appendLog("[$topic] ${sanitizeLog(payload)}")
        }
    }

    private fun applySnapshot(snap: JSONObject) {
        latestSnapshot = snap
        val phase = snap.optString("phase", "unknown")
        val rev = snap.optLong("revision", 0L)
        val settings = snap.optJSONObject("settings")
        val mode = settings?.optString("proxyMode", "rule") ?: "rule"
        val ipv6 = settings?.optBoolean("ipv6Enabled", false) ?: false
        val poolMode = snap.optBoolean("poolMode", false)
        val activeId = snap.optString("activeProfileId", "")
        val interception = snap.optJSONObject("activeInterception")
        val interceptText = if (interception == null) {
            "none"
        } else {
            "${interception.optString("kind")}(gen=${interception.optLong("generation")})"
        }
        val stats = snap.optJSONObject("stats")
        val fdCount = stats?.optLong("openFdCount", -1L) ?: -1L
        val sessionActive = stats?.optBoolean("sessionActive", false) ?: false
        val lastError = snap.optString("lastError", "")
        val profiles = snap.optJSONArray("profiles")
        val profileCount = profiles?.length() ?: 0

        statusView.text = buildString {
            appendLine("PHASE   $phase   (rev=$rev, rpc=$sessionActive, fd=$fdCount)")
            appendLine("MODE    ${mode.uppercase(Locale.US)}   POOL=$poolMode   TUN=$interceptText")
            append("PROFILES=$profileCount   ACTIVE=${if (activeId.isEmpty()) "-" else activeId.take(8)}")
            if (lastError.isNotEmpty()) {
                appendLine()
                append("LAST_ERR  $lastError")
            }
        }

        if (ipv6Check.isChecked != ipv6) {
            ipv6Check.setOnCheckedChangeListener(null)
            ipv6Check.isChecked = ipv6
            ipv6Check.setOnCheckedChangeListener { _, isChecked ->
                dispatch("setIpv6", JSONObject().put("enabled", isChecked))
            }
        }

        modeButtons.forEach { (key, btn) ->
            val selected = key.equals(mode, ignoreCase = true)
            styleButton(btn, accent = selected)
        }

        renderProfiles(profiles, activeId, poolMode)
    }

    private fun renderProfiles(profiles: JSONArray?, activeId: String, poolMode: Boolean) {
        profilesContainer.removeAllViews()
        if (profiles == null || profiles.length() == 0) {
            profilesContainer.addView(monoText("No profiles imported yet.", TEXT_MUTED, 11f))
            return
        }
        for (i in 0 until profiles.length()) {
            val rec = profiles.optJSONObject(i) ?: continue
            val id = rec.optString("id")
            val name = rec.optString("name", id)
            val host = rec.optString("host", "-")
            val hasUrl = rec.optBoolean("hasUrl", false)
            val inPool = rec.optBoolean("enabledInPool", true)
            val isActive = id == activeId

            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(8), dp(6), dp(8), dp(6))
                background = roundedBox(if (isActive) BG_SELECTED else BG_CONSOLE, if (isActive) ACCENT_CYAN else BORDER_DIM)
            }
            val label = monoText(
                "${if (isActive) "● " else "○ "}$name ($host) url=$hasUrl pool=$inPool",
                if (isActive) TEXT_PRIMARY else TEXT_SECONDARY,
                11f
            )
            row.addView(label, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))

            if (poolMode) {
                row.addView(actionButton(if (inPool) "Pool:ON" else "Pool:OFF") {
                    dispatch("setProfilePoolEnabled", JSONObject().put("id", id).put("enabled", !inPool))
                })
            } else {
                row.addView(actionButton(if (isActive) "Active" else "Use") {
                    dispatch("selectProfile", JSONObject().put("id", id))
                })
            }
            profilesContainer.addView(
                row,
                LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                    topMargin = dp(6)
                }
            )
        }
    }

    private fun requestVpnStart() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            pendingVpnStart = true
            notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            return
        }
        proceedVpnPrepare()
    }

    private fun proceedVpnPrepare() {
        val prepareIntent = VpnService.prepare(this)
        if (prepareIntent != null) {
            vpnPermissionLauncher.launch(prepareIntent)
        } else {
            startVpnWithCurrentPlan()
        }
    }

    private fun startVpnWithCurrentPlan() {
        val plan = JSONObject().put("enableIpv6", ipv6Check.isChecked)
        client.startVpn(plan.toString()) { report("startVpn", it) }
    }

    private fun pasteUrlFromClipboard() {
        val cm = getSystemService(ClipboardManager::class.java)
        val clip = cm?.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString()?.trim().orEmpty()
        if (clip.isEmpty()) {
            appendLog("[CLIP] Clipboard is empty")
        } else {
            urlInput.setText(clip)
            appendLog("[CLIP] Pasted ${clip.length} chars")
        }
    }

    private fun importSubscription() {
        val url = urlInput.text.toString().trim()
        if (url.isEmpty()) {
            appendLog("[SUB] Please enter or paste a subscription URL")
            return
        }
        val payload = JSONObject().put("url", url)
        val name = nameInput.text.toString().trim()
        if (name.isNotEmpty()) payload.put("name", name)
        appendLog("[SUB] Importing subscription...")
        val req = JSONObject(payload.toString()).put("cmd", "importSubscription")
        client.dispatchCommand(req.toString()) { reply ->
            if (runCatching { JSONObject(reply).optBoolean("ok") }.getOrDefault(false)) {
                if (urlInput.text.toString().trim() == url && nameInput.text.toString().trim() == name) {
                    urlInput.setText("")
                    nameInput.setText("")
                }
            }
            report("importSubscription", reply)
        }
    }

    private fun togglePoolMode() {
        val next = !(latestSnapshot?.optBoolean("poolMode", false) ?: false)
        dispatch("setPoolMode", JSONObject().put("enabled", next))
    }

    private fun toggleSamplePersonalRule() {
        val settings = latestSnapshot?.optJSONObject("settings")
        if (settings == null) {
            appendLog("[RULE] Snapshot not ready yet")
            return
        }
        val existingDirect = settings.optJSONArray("directRules") ?: JSONArray()
        val existingProxy = settings.optJSONArray("proxyRules") ?: JSONArray()
        val nextDirect = JSONArray()
        var existed = false
        for (i in 0 until existingDirect.length()) {
            val item = existingDirect.optString(i)
            if (item == TEST_DIRECT_RULE) {
                existed = true
            } else if (item.isNotEmpty()) {
                nextDirect.put(item)
            }
        }
        if (!existed) nextDirect.put(TEST_DIRECT_RULE)
        val payload = JSONObject()
            .put("directRules", nextDirect)
            .put("proxyRules", existingProxy)
        dispatch("setPersonalRules", payload)
    }

    private fun fetchProxyGroups() {
        val req = JSONObject().put("cmd", "getProxyGroups").toString()
        client.dispatchCommand(req) { reply ->
            report("getProxyGroups", reply)
            val data = runCatching { JSONObject(reply).optJSONObject("data") }.getOrNull() ?: return@dispatchCommand
            val groups = data.optJSONArray("groups") ?: return@dispatchCommand
            if (groups.length() > 0) {
                val first = groups.optJSONObject(0) ?: return@dispatchCommand
                val gName = first.optString("name", "")
                val all = first.optJSONArray("all")
                val firstNode = all?.optString(0, "") ?: ""
                if (gName.isNotEmpty() && groupInput.text.isNullOrBlank()) groupInput.setText(gName)
                if (firstNode.isNotEmpty() && nodeInput.text.isNullOrBlank()) nodeInput.setText(firstNode)
            }
        }
    }

    private fun startDelayTest() {
        val payload = JSONObject().put("cmd", "startDelayTest")
        val g = groupInput.text.toString().trim()
        if (g.isNotEmpty()) payload.put("group", g)
        client.dispatchCommand(payload.toString()) { reply ->
            report("startDelayTest", reply)
            val runId = runCatching { JSONObject(reply).optJSONObject("data")?.optLong("runId", 0L) }.getOrNull()
            if (runId != null && runId > 0L) latestDelayRunId = runId
        }
    }

    private fun activeProfileId(): String? =
        latestSnapshot?.optString("activeProfileId", "")?.takeIf { it.isNotEmpty() }

    private fun dispatch(cmd: String, extra: JSONObject = JSONObject()) {
        val req = JSONObject(extra.toString()).put("cmd", cmd)
        client.dispatchCommand(req.toString()) { report(cmd, it) }
    }

    private fun report(label: String, reply: String) {
        val json = runCatching { JSONObject(reply) }.getOrNull()
        if (json == null) {
            appendLog("[$label] invalid JSON reply")
            return
        }
        val ok = json.optBoolean("ok", false)
        if (ok) {
            val data = json.opt("data")
            val summary = when (label) {
                "snapshot", "importSubscription", "refreshSubscription", "deleteSubscription",
                "selectProfile", "setPoolMode", "setProfilePoolEnabled", "setMode",
                "setIpv6", "setPersonalRules" -> {
                    val obj = data as? JSONObject
                    "phase=${obj?.optString("phase")} rev=${obj?.optLong("revision")}"
                }
                "getConnections" -> {
                    val obj = data as? JSONObject
                    "items=${obj?.optJSONArray("items")?.length() ?: 0} total=${obj?.optInt("total", 0)}"
                }
                "getLogs" -> {
                    val obj = data as? JSONObject
                    "items=${obj?.optJSONArray("items")?.length() ?: 0} latestSeq=${obj?.optLong("latestSeq", 0)}"
                }
                "probeExitIp" -> {
                    val obj = data as? JSONObject
                    val info = obj?.optJSONObject("info")
                    "viaTunnel=${obj?.optBoolean("viaTunnel")} ip=${info?.optString("ip", "-")}"
                }
                else -> sanitizeLog(data?.toString() ?: "ok")
            }
            appendLog("[$label] OK  $summary")
        } else {
            appendLog("[$label] ERR(${json.optString("code", "ERR")}): ${sanitizeLog(json.optString("error", "failed"))}")
        }
    }

    private fun sanitizeLog(raw: String): String =
        raw.replace(Regex("https?://[^\\s\"']+", RegexOption.IGNORE_CASE), "[redacted-url]").take(220)

    private fun appendLog(msg: String) {
        val safeMsg = sanitizeLog(msg)
        val ts = SimpleDateFormat("HH:mm:ss", Locale.US).format(Date())
        runOnUiThread {
            logView.append("[$ts] $safeMsg\n")
            if (logView.length() > 16000) {
                logView.text = logView.text.takeLast(12000)
            }
            logScroll.post { logScroll.fullScroll(ScrollView.FOCUS_DOWN) }
        }
    }

    private fun formatRate(bytesPerSec: Long): String = when {
        bytesPerSec >= 1024 * 1024 -> String.format(Locale.US, "%.2f MB/s", bytesPerSec / (1024.0 * 1024.0))
        bytesPerSec >= 1024 -> String.format(Locale.US, "%.1f KB/s", bytesPerSec / 1024.0)
        else -> "$bytesPerSec B/s"
    }

    private fun card(): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        background = roundedBox(BG_CARD, BORDER_DIM)
        setPadding(dp(12), dp(10), dp(12), dp(10))
    }

    private fun cardLp(): LinearLayout.LayoutParams = LinearLayout.LayoutParams(
        LinearLayout.LayoutParams.MATCH_PARENT,
        LinearLayout.LayoutParams.WRAP_CONTENT
    ).apply {
        bottomMargin = dp(10)
    }

    private fun inputLp(): LinearLayout.LayoutParams = LinearLayout.LayoutParams(
        LinearLayout.LayoutParams.MATCH_PARENT,
        LinearLayout.LayoutParams.WRAP_CONTENT
    ).apply {
        topMargin = dp(6)
    }

    private fun sectionHeader(text: String): TextView = monoText(text, TEXT_MUTED, 11f).apply {
        setPadding(0, 0, 0, dp(6))
    }

    private fun monoText(text: String, color: Int, sizeSp: Float): TextView = TextView(this).apply {
        this.text = text
        setTextColor(color)
        textSize = sizeSp
        typeface = Typeface.MONOSPACE
    }

    private fun darkInput(hintText: String, inputTypeFlags: Int): EditText = EditText(this).apply {
        hint = hintText
        setHintTextColor(TEXT_MUTED)
        setTextColor(TEXT_PRIMARY)
        textSize = 12f
        typeface = Typeface.MONOSPACE
        inputType = inputTypeFlags
        isSingleLine = true
        background = roundedBox(BG_CONSOLE, BORDER_DIM)
        setPadding(dp(10), dp(8), dp(10), dp(8))
    }

    private fun actionButton(label: String, accent: Boolean = false, onClick: () -> Unit): Button =
        Button(this).apply {
            text = label
            isAllCaps = false
            textSize = 11.5f
            typeface = Typeface.MONOSPACE
            minHeight = 0
            minimumHeight = 0
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(10), dp(8), dp(10), dp(8))
            styleButton(this, accent)
            setOnClickListener { onClick() }
        }

    private fun styleButton(btn: Button, accent: Boolean) {
        btn.setTextColor(if (accent) BG_CANVAS else TEXT_PRIMARY)
        btn.background = roundedBox(if (accent) ACCENT_CYAN else BG_BUTTON, if (accent) ACCENT_CYAN else BORDER_DIM)
    }

    private fun buttonRow(vararg views: View): LinearLayout = LinearLayout(this).apply {
        orientation = LinearLayout.HORIZONTAL
        setPadding(0, dp(6), 0, 0)
        views.forEachIndexed { idx, v ->
            val lp = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                if (idx > 0) leftMargin = dp(6)
            }
            addView(v, lp)
        }
    }

    private fun roundedBox(fillColor: Int, strokeColor: Int): GradientDrawable = GradientDrawable().apply {
        setColor(fillColor)
        setStroke(dp(1), strokeColor)
        cornerRadius = dp(4).toFloat()
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt().coerceAtLeast(1)

    companion object {
        private const val TEST_DIRECT_RULE = "tide07-m3-test.example.cn"
        private val BG_CANVAS = Color.parseColor("#0E0F12")
        private val BG_CARD = Color.parseColor("#14161B")
        private val BG_CONSOLE = Color.parseColor("#0B0C0F")
        private val BG_BUTTON = Color.parseColor("#1C2029")
        private val BG_SELECTED = Color.parseColor("#132330")
        private val BORDER_DIM = Color.parseColor("#262A34")
        private val TEXT_PRIMARY = Color.parseColor("#F4F4F5")
        private val TEXT_SECONDARY = Color.parseColor("#C4C9D4")
        private val TEXT_MUTED = Color.parseColor("#7D8596")
        private val ACCENT_CYAN = Color.parseColor("#38BDF8")
    }
}

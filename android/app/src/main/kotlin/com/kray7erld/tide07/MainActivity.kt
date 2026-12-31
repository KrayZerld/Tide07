package com.kray7erld.tide07

import android.graphics.Color
import android.graphics.Typeface
import android.net.VpnService
import android.os.Bundle
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import com.kray7erld.tide07.ipc.TideControlClient
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : AppCompatActivity() {

    private lateinit var logView: TextView
    private lateinit var logScroll: ScrollView
    private lateinit var client: TideControlClient

    private val vpnPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            if (result.resultCode == RESULT_OK) {
                client.startVpn(done = ::report)
            } else {
                appendLog("[UI] VPN authorization denied by user")
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#0E0F12"))
            setPadding(36, 96, 36, 48)
        }

        val title = TextView(this).apply {
            text = "TIDE / 07  ·  ANDROID CONTROL"
            setTextColor(Color.parseColor("#F4F4F5"))
            textSize = 18f
            typeface = Typeface.MONOSPACE
            setPadding(0, 0, 0, 24)
        }
        root.addView(title)

        val actions = listOf(
            "1. Query snapshot" to { client.getSnapshotJson(::report) },
            "2. Start Standby" to { client.startStandby(::report) },
            "3. Authorize & Start TUN VPN" to { requestVpnThenRun() },
            "4. Stop TUN VPN" to { client.stopVpn(::report) }
        )

        actions.forEach { (label, onClick) ->
            val btn = Button(this).apply {
                text = label
                isAllCaps = false
                setTextColor(Color.parseColor("#E4E4E7"))
                setBackgroundColor(Color.parseColor("#181A20"))
                gravity = Gravity.START or Gravity.CENTER_VERTICAL
                setPadding(28, 20, 28, 20)
                setOnClickListener { onClick() }
            }
            val lp = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                bottomMargin = 14
            }
            root.addView(btn, lp)
        }

        logView = TextView(this).apply {
            setTextColor(Color.parseColor("#38BDF8"))
            textSize = 12f
            typeface = Typeface.MONOSPACE
            text = "Connecting to Tide07...\n"
        }
        logScroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#121419"))
            setPadding(24, 20, 24, 20)
            addView(logView)
        }
        val scrollLp = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            0,
            1f
        ).apply {
            topMargin = 16
        }
        root.addView(logScroll, scrollLp)

        setContentView(root)
        client = TideControlClient(this) { topic, payload ->
            if (topic == "state") appendLog(JSONObject(payload).optString("phase"))
            if (topic == "error") appendLog("Core error")
        }
        client.connect()
    }

    override fun onDestroy() {
        client.close()
        super.onDestroy()
    }

    private fun requestVpnThenRun() {
        val prepareIntent = VpnService.prepare(this)
        if (prepareIntent != null) vpnPermissionLauncher.launch(prepareIntent)
        else client.startVpn(done = ::report)
    }

    private fun report(reply: String) {
        val json = JSONObject(reply)
        appendLog(if (json.optBoolean("ok")) "OK" else json.optString("code", "Failed"))
    }

    private fun appendLog(msg: String) {
        val ts = SimpleDateFormat("HH:mm:ss", Locale.US).format(Date())
        runOnUiThread {
            logView.append("[$ts] $msg\n")
            logScroll.post { logScroll.fullScroll(ScrollView.FOCUS_DOWN) }
        }
    }
}

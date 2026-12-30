package com.kray7erld.tide07

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Color
import android.graphics.Typeface
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import com.kray7erld.tide07.vpn.TideVpnService
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : AppCompatActivity() {

    private lateinit var logView: TextView
    private lateinit var logScroll: ScrollView
    private var pendingVpnAction: String? = null

    private val vpnPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val action = pendingVpnAction
            pendingVpnAction = null
            if (result.resultCode == RESULT_OK && action != null) {
                dispatchVpnAction(action, foreground = true)
            } else {
                appendLog("[UI] VPN authorization denied by user")
            }
        }

    private val logReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val msg = intent?.getStringExtra(TideVpnService.EXTRA_MESSAGE) ?: return
            appendLog(msg)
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
            text = "TIDE / 07  ·  M0 ANDROID PROBE"
            setTextColor(Color.parseColor("#F4F4F5"))
            textSize = 18f
            typeface = Typeface.MONOSPACE
            setPadding(0, 0, 0, 24)
        }
        root.addView(title)

        val actions = listOf(
            "1. Init Core (hello + init + apply)" to {
                dispatchVpnAction(TideVpnService.ACTION_INIT_CORE, foreground = false)
            },
            "2. Start Standby (No VPN Auth)" to {
                dispatchVpnAction(TideVpnService.ACTION_START_STANDBY, foreground = false)
            },
            "3. Authorize & Start TUN VPN" to {
                requestVpnThenRun(TideVpnService.ACTION_START_VPN)
            },
            "4. Stop TUN VPN" to {
                dispatchVpnAction(TideVpnService.ACTION_STOP_VPN, foreground = false)
            },
            "5. Stress 100x Start/Stop (FD Check)" to {
                requestVpnThenRun(TideVpnService.ACTION_STRESS_100)
            },
            "6. Query FD & Protect Stats" to {
                dispatchVpnAction(TideVpnService.ACTION_GET_STATS, foreground = false)
            },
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
            text = "Ready. Tap step 1 to verify libconcord.so + JNI.\n"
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
    }

    override fun onStart() {
        super.onStart()
        val filter = IntentFilter(TideVpnService.BROADCAST_LOG)
        ContextCompat.registerReceiver(
            this,
            logReceiver,
            filter,
            ContextCompat.RECEIVER_NOT_EXPORTED
        )
    }

    override fun onStop() {
        unregisterReceiver(logReceiver)
        super.onStop()
    }

    private fun requestVpnThenRun(action: String) {
        val prepareIntent = VpnService.prepare(this)
        if (prepareIntent != null) {
            pendingVpnAction = action
            vpnPermissionLauncher.launch(prepareIntent)
        } else {
            dispatchVpnAction(action, foreground = true)
        }
    }

    private fun dispatchVpnAction(action: String, foreground: Boolean) {
        val intent = Intent(this, TideVpnService::class.java).apply {
            this.action = action
        }
        if (foreground && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            startForegroundService(intent)
        } else {
            startService(intent)
        }
        appendLog("[UI] Dispatched $action")
    }

    private fun appendLog(msg: String) {
        val ts = SimpleDateFormat("HH:mm:ss", Locale.US).format(Date())
        runOnUiThread {
            logView.append("[$ts] $msg\n")
            logScroll.post { logScroll.fullScroll(ScrollView.FOCUS_DOWN) }
        }
    }
}

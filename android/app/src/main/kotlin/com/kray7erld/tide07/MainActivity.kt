package com.kray7erld.tide07

import android.Manifest
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import com.kray7erld.tide07.ui.qr.QrScannerDialog
import com.kray7erld.tide07.ui.shell.TideAppShell
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideTheme

class MainActivity : ComponentActivity() {

    private val viewModel: TideViewModel by viewModels()
    private var pendingVpnStart = false
    private var showQrScanner by mutableStateOf(false)
    private var qrCallback: ((String) -> Unit)? = null

    private val vpnPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            if (result.resultCode == RESULT_OK) {
                viewModel.startVpn()
            } else {
                viewModel.toast("未授予 VPN 权限，无法启动隧道", isError = true)
            }
        }

    private val notificationPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) {
            if (pendingVpnStart) {
                pendingVpnStart = false
                proceedVpnPrepare()
            }
        }

    private val cameraPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) {
                showQrScanner = true
            } else {
                qrCallback = null
                viewModel.toast("需要相机权限才能扫描订阅二维码", isError = true)
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)

        setContent {
            TideTheme {
                TideAppShell(
                    viewModel = viewModel,
                    onRequestStartVpn = ::requestVpnStart,
                    onRequestScanQr = ::requestScanQr,
                )
                if (showQrScanner) {
                    QrScannerDialog(
                        onResult = { scanned ->
                            showQrScanner = false
                            val cb = qrCallback
                            qrCallback = null
                            cb?.invoke(scanned)
                        },
                        onDismiss = {
                            showQrScanner = false
                            qrCallback = null
                        },
                    )
                }
            }
        }
    }

    private fun requestScanQr(onScanned: (String) -> Unit) {
        qrCallback = onScanned
        val granted = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.CAMERA,
        ) == PackageManager.PERMISSION_GRANTED
        if (granted) {
            showQrScanner = true
        } else {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    private fun requestVpnStart() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                this,
                Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                pendingVpnStart = true
                notificationPermissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
                return
            }
        }
        proceedVpnPrepare()
    }

    private fun proceedVpnPrepare() {
        val intent = VpnService.prepare(this)
        if (intent != null) {
            vpnPermissionLauncher.launch(intent)
        } else {
            viewModel.startVpn()
        }
    }
}

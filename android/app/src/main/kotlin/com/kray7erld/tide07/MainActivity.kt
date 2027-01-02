package com.kray7erld.tide07

import android.Manifest
import android.app.UiModeManager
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
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.ThemeMode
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
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        setContent {
            val appearance by viewModel.appearance.collectAsStateWithLifecycle()
            val systemDark = isSystemInDarkTheme()
            val useDarkTheme = when (appearance.themeMode) {
                ThemeMode.SYSTEM -> systemDark
                ThemeMode.LIGHT -> false
                ThemeMode.DARK -> true
            }

            DisposableEffect(appearance.themeMode) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    val uiModeManager = getSystemService(UiModeManager::class.java)
                    val targetNightMode = when (appearance.themeMode) {
                        ThemeMode.SYSTEM -> UiModeManager.MODE_NIGHT_AUTO
                        ThemeMode.LIGHT -> UiModeManager.MODE_NIGHT_NO
                        ThemeMode.DARK -> UiModeManager.MODE_NIGHT_YES
                    }
                    runCatching { uiModeManager?.setApplicationNightMode(targetNightMode) }
                }
                onDispose {}
            }

            DisposableEffect(useDarkTheme) {
                enableEdgeToEdge(
                    statusBarStyle = if (useDarkTheme) {
                        SystemBarStyle.dark(Color.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    },
                    navigationBarStyle = if (useDarkTheme) {
                        SystemBarStyle.dark(Color.TRANSPARENT)
                    } else {
                        SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                    },
                )
                onDispose {}
            }

            TideTheme(
                darkTheme = useDarkTheme,
                dynamicColor = appearance.dynamicColor,
            ) {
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

    override fun onStart() {
        super.onStart()
        viewModel.setUiForeground(true)
    }

    override fun onStop() {
        viewModel.setUiForeground(false)
        super.onStop()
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

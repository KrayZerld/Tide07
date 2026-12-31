package com.kray7erld.tide07.ui.qr

import android.view.ViewGroup
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

@Composable
fun QrScannerDialog(
    onResult: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    val lifecycleOwner = LocalLifecycleOwner.current
    val analyzerExecutor = remember { Executors.newSingleThreadExecutor() }
    val delivered = remember { AtomicBoolean(false) }
    val disposed = remember { AtomicBoolean(false) }
    val boundProvider = remember { arrayOfNulls<ProcessCameraProvider>(1) }
    val boundPreview = remember { arrayOfNulls<Preview>(1) }
    val boundAnalysis = remember { arrayOfNulls<ImageAnalysis>(1) }

    DisposableEffect(Unit) {
        onDispose {
            disposed.set(true)
            boundAnalysis[0]?.clearAnalyzer()
            val provider = boundProvider[0]
            val p = boundPreview[0]
            val a = boundAnalysis[0]
            if (provider != null) {
                runCatching {
                    when {
                        p != null && a != null -> provider.unbind(p, a)
                        p != null -> provider.unbind(p)
                        a != null -> provider.unbind(a)
                    }
                }
            }
            boundProvider[0] = null
            boundPreview[0] = null
            boundAnalysis[0] = null
            analyzerExecutor.shutdown()
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black),
        ) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    val previewView = PreviewView(ctx).apply {
                        layoutParams = ViewGroup.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT,
                        )
                        scaleType = PreviewView.ScaleType.FILL_CENTER
                    }
                    val future = ProcessCameraProvider.getInstance(ctx)
                    future.addListener({
                        if (disposed.get()) return@addListener
                        val provider = runCatching { future.get() }.getOrNull() ?: return@addListener
                        val preview = Preview.Builder().build().also {
                            it.setSurfaceProvider(previewView.surfaceProvider)
                        }
                        val analysis = ImageAnalysis.Builder()
                            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                            .build()
                        val decoder = ZxingQrAnalyzer { raw ->
                            if (!disposed.get() && delivered.compareAndSet(false, true)) {
                                ContextCompat.getMainExecutor(ctx).execute {
                                    if (!disposed.get()) onResult(raw)
                                }
                            }
                        }
                        analysis.setAnalyzer(analyzerExecutor, decoder)
                        val bound = runCatching {
                            provider.bindToLifecycle(
                                lifecycleOwner,
                                CameraSelector.DEFAULT_BACK_CAMERA,
                                preview,
                                analysis,
                            )
                        }.isSuccess
                        if (bound && !disposed.get()) {
                            boundProvider[0] = provider
                            boundPreview[0] = preview
                            boundAnalysis[0] = analysis
                        } else {
                            analysis.clearAnalyzer()
                            runCatching { provider.unbind(preview, analysis) }
                        }
                    }, ContextCompat.getMainExecutor(ctx))
                    previewView
                },
            )

            // Darkroom Swiss viewfinder overlay
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.statusBars)
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(20.dp),
                verticalArrangement = Arrangement.SpaceBetween,
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "SCAN SUBSCRIPTION QR",
                        style = TideText.Masthead,
                    )
                    TideGhostButton(
                        text = "CLOSE",
                        onClick = onDismiss,
                        modifier = Modifier.height(32.dp),
                    )
                }

                Box(
                    modifier = Modifier
                        .size(240.dp)
                        .border(1.5.dp, TideColors.Accent, TideRadii.Card),
                )

                Text(
                    text = "将订阅二维码对准取景框，离线识别后自动填入",
                    style = TideText.Caption.copy(color = TideColors.Ink),
                    modifier = Modifier
                        .background(TideColors.FloatBg, TideRadii.Control)
                        .border(1.dp, TideColors.RuleStrong, TideRadii.Control)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }
    }
}

private class ZxingQrAnalyzer(
    private val onDecoded: (String) -> Unit,
) : ImageAnalysis.Analyzer {

    private val reader = MultiFormatReader().apply {
        setHints(
            mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
            )
        )
    }

    override fun analyze(image: ImageProxy) {
        try {
            val plane = image.planes.firstOrNull() ?: return
            val buffer = plane.buffer
            val data = ByteArray(buffer.remaining())
            buffer.get(data)
            val width = image.width
            val height = image.height
            val source = PlanarYUVLuminanceSource(
                data,
                plane.rowStride,
                height,
                0,
                0,
                width,
                height,
                false,
            )
            val bitmap = BinaryBitmap(HybridBinarizer(source))
            val result = runCatching { reader.decodeWithState(bitmap) }.getOrNull()
            val text = result?.text?.trim().orEmpty()
            if (text.isNotEmpty()) {
                onDecoded(text)
            }
        } finally {
            reader.reset()
            image.close()
        }
    }
}

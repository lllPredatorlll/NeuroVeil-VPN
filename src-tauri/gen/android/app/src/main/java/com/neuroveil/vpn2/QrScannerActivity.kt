package com.neuroveil.vpn2

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.util.Size
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.FocusMeteringAction
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.RGBLuminanceSource
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import java.util.EnumMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

class QrScannerActivity : AppCompatActivity() {

    companion object {
        const val EXTRA_QR_TEXT = "com.neuroveil.vpn2.EXTRA_QR_TEXT"
    }

    private lateinit var previewView: PreviewView
    private lateinit var overlayView: ScannerOverlayView
    private lateinit var statusText: TextView
    private lateinit var torchBtn: TextView
    private lateinit var permissionBox: LinearLayout
    private lateinit var topBar: LinearLayout
    private lateinit var bottomBar: LinearLayout

    private var camera: Camera? = null
    private var torchEnabled: Boolean = false
    private val deliveredResult = AtomicBoolean(false)
    private val analysisExecutor: ExecutorService = Executors.newSingleThreadExecutor()

    private val qrReader: MultiFormatReader by lazy {
        MultiFormatReader().apply {
            val hints = EnumMap<DecodeHintType, Any>(DecodeHintType::class.java)
            hints[DecodeHintType.POSSIBLE_FORMATS] = listOf(BarcodeFormat.QR_CODE)
            hints[DecodeHintType.TRY_HARDER] = true
            hints[DecodeHintType.CHARACTER_SET] = "UTF-8"
            setHints(hints)
        }
    }

    private val cameraPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        if (granted) {
            permissionBox.visibility = View.GONE
            startCamera()
        } else {
            permissionBox.visibility = View.VISIBLE
            statusText.text = "Нет доступа к камере. Вы можете разрешить доступ или выбрать фото QR из галереи."
        }
    }

    private val galleryPickerLauncher = registerForActivityResult(
        ActivityResultContracts.GetContent()
    ) { uri: Uri? ->
        if (uri != null) {
            decodeQrFromGalleryUri(uri)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT

        buildUi()

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA)
            == PackageManager.PERMISSION_GRANTED
        ) {
            permissionBox.visibility = View.GONE
            startCamera()
        } else {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    override fun onResume() {
        super.onResume()
        if (
            camera == null &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
        ) {
            permissionBox.visibility = View.GONE
            startCamera()
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        analysisExecutor.shutdown()
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics
        ).toInt()
    }

    private fun makePillBackground(fillHex: String, strokeHex: String, radiusDp: Int = 14): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(radiusDp).toFloat()
            setColor(Color.parseColor(fillHex))
            setStroke(dp(1), Color.parseColor(strokeHex))
        }
    }

    private fun buildUi() {
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#090d16"))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        }

        // 1. Live camera preview
        previewView = PreviewView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            scaleType = PreviewView.ScaleType.FILL_CENTER
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
        previewView.setOnTouchListener { view, event ->
            if (event.action == MotionEvent.ACTION_UP) {
                val cam = camera
                if (cam != null) {
                    val point = previewView.meteringPointFactory.createPoint(event.x, event.y)
                    val action = FocusMeteringAction.Builder(point)
                        .setAutoCancelDuration(3, TimeUnit.SECONDS)
                        .build()
                    runCatching { cam.cameraControl.startFocusAndMetering(action) }
                }
                view.performClick()
            }
            true
        }
        root.addView(previewView)

        // 2. Darkened viewfinder overlay with animated NeuroVeil cyan scan line
        overlayView = ScannerOverlayView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        }
        root.addView(overlayView)

        // 3. Top bar (Close + Title + Torch)
        topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(14))
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP
            )
        }

        val closeBtn = TextView(this).apply {
            text = "✕"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = makePillBackground("#B80F172A", "#66334155", 12)
            layoutParams = LinearLayout.LayoutParams(dp(42), dp(42))
            setOnClickListener {
                setResult(Activity.RESULT_CANCELED)
                finish()
            }
        }
        topBar.addView(closeBtn)

        val titleView = TextView(this).apply {
            text = "Сканер QR-кода"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        topBar.addView(titleView)

        torchBtn = TextView(this).apply {
            text = "⚡"
            setTextColor(Color.parseColor("#CBD5E1"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = makePillBackground("#B80F172A", "#66334155", 12)
            layoutParams = LinearLayout.LayoutParams(dp(42), dp(42))
            setOnClickListener { toggleTorch() }
        }
        topBar.addView(torchBtn)
        root.addView(topBar)

        // 4. Center permission fallback panel (shown only when camera permission is denied)
        permissionBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            visibility = View.GONE
            background = makePillBackground("#E60F172A", "#8822D3EE", 18)
            setPadding(dp(20), dp(20), dp(20), dp(20))
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.CENTER
            ).apply {
                leftMargin = dp(28)
                rightMargin = dp(28)
            }
        }
        val permTitle = TextView(this).apply {
            text = "Требуется доступ к камере"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
        }
        val permDesc = TextView(this).apply {
            text = "Разрешите камере сканировать QR-коды ключей или выберите скриншот QR из галереи ниже."
            setTextColor(Color.parseColor("#94A3B8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            setPadding(0, dp(8), 0, dp(14))
        }
        val permBtn = TextView(this).apply {
            text = "Открыть настройки камеры"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = makePillBackground("#0891B2", "#22D3EE", 12)
            setPadding(dp(16), dp(11), dp(16), dp(11))
            setOnClickListener {
                val intent = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:$packageName")
                )
                runCatching { startActivity(intent) }
            }
        }
        permissionBox.addView(permTitle)
        permissionBox.addView(permDesc)
        permissionBox.addView(permBtn)
        root.addView(permissionBox)

        // 5. Bottom hint + gallery picker button
        bottomBar = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(dp(20), dp(12), dp(20), dp(24))
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM
            )
        }

        statusText = TextView(this).apply {
            text = "Наведите камеру на QR-код ключа NeuroVeil\n(veil://, obscure://, vless://, hydra://, enigma://, awg://, hy2://, .conf)"
            setTextColor(Color.parseColor("#E2E8F0"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f)
            gravity = Gravity.CENTER
            background = makePillBackground("#B80F172A", "#4438BDF8", 12)
            setPadding(dp(14), dp(10), dp(14), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                bottomMargin = dp(12)
            }
        }
        bottomBar.addView(statusText)

        val galleryBtn = TextView(this).apply {
            text = "Выбрать фото / скриншот QR из галереи"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = makePillBackground("#CC0E7490", "#AA22D3EE", 14)
            setPadding(dp(18), dp(13), dp(18), dp(13))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
            setOnClickListener {
                runCatching { galleryPickerLauncher.launch("image/*") }
                    .onFailure {
                        Toast.makeText(
                            this@QrScannerActivity,
                            "Не удалось открыть галерею: ${it.message}",
                            Toast.LENGTH_SHORT
                        ).show()
                    }
            }
        }
        bottomBar.addView(galleryBtn)
        root.addView(bottomBar)

        // Apply system bar insets (notch / gesture bar)
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            topBar.setPadding(dp(16), bars.top + dp(12), dp(16), dp(12))
            bottomBar.setPadding(dp(20), dp(12), dp(20), bars.bottom + dp(20))
            insets
        }

        setContentView(root)
    }

    private fun toggleTorch() {
        val cam = camera ?: return
        if (!cam.cameraInfo.hasFlashUnit()) {
            Toast.makeText(this, "Фонарик недоступен на этом устройстве", Toast.LENGTH_SHORT).show()
            return
        }
        torchEnabled = !torchEnabled
        cam.cameraControl.enableTorch(torchEnabled)
        if (torchEnabled) {
            torchBtn.setTextColor(Color.parseColor("#0F172A"))
            torchBtn.background = makePillBackground("#FACC15", "#FEF08A", 12)
        } else {
            torchBtn.setTextColor(Color.parseColor("#CBD5E1"))
            torchBtn.background = makePillBackground("#B80F172A", "#66334155", 12)
        }
    }

    private fun startCamera() {
        val providerFuture = ProcessCameraProvider.getInstance(this)
        providerFuture.addListener({
            val provider = runCatching { providerFuture.get() }.getOrElse { err ->
                statusText.text = "Ошибка камеры: ${err.message}"
                return@addListener
            }

            val preview = Preview.Builder().build().also {
                it.surfaceProvider = previewView.surfaceProvider
            }

            val resSelector = ResolutionSelector.Builder()
                .setResolutionStrategy(
                    ResolutionStrategy(
                        Size(1280, 720),
                        ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER
                    )
                )
                .build()

            val analysis = ImageAnalysis.Builder()
                .setResolutionSelector(resSelector)
                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .build()

            analysis.setAnalyzer(analysisExecutor) { imageProxy ->
                analyzeCameraFrame(imageProxy)
            }

            val selector = if (provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                CameraSelector.DEFAULT_BACK_CAMERA
            } else {
                CameraSelector.DEFAULT_FRONT_CAMERA
            }

            try {
                provider.unbindAll()
                camera = provider.bindToLifecycle(this, selector, preview, analysis)
            } catch (e: Throwable) {
                statusText.text = "Не удалось запустить камеру: ${e.message}"
            }
        }, ContextCompat.getMainExecutor(this))
    }

    private fun analyzeCameraFrame(imageProxy: ImageProxy) {
        if (deliveredResult.get()) {
            imageProxy.close()
            return
        }
        try {
            val yPlane = imageProxy.planes.firstOrNull() ?: return
            val width = imageProxy.width
            val height = imageProxy.height
            val rowStride = yPlane.rowStride
            val pixelStride = yPlane.pixelStride
            val buffer = yPlane.buffer
            val yBytes = ByteArray(width * height)

            if (pixelStride == 1 && rowStride == width) {
                buffer.get(yBytes, 0, yBytes.size)
            } else {
                val rowBuf = ByteArray(rowStride)
                for (row in 0 until height) {
                    val remaining = buffer.remaining()
                    val toRead = minOf(rowStride, remaining)
                    if (toRead <= 0) break
                    buffer.get(rowBuf, 0, toRead)
                    if (pixelStride == 1) {
                        System.arraycopy(rowBuf, 0, yBytes, row * width, minOf(width, toRead))
                    } else {
                        for (col in 0 until width) {
                            val idx = col * pixelStride
                            if (idx < toRead) {
                                yBytes[row * width + col] = rowBuf[idx]
                            }
                        }
                    }
                }
            }

            val decoded = decodeYuvFrame(yBytes, width, height)
            if (!decoded.isNullOrBlank()) {
                deliverQrText(decoded.trim())
            }
        } catch (_: Throwable) {
            // Ignore transient frame decode exceptions
        } finally {
            imageProxy.close()
        }
    }

    private fun decodeYuvFrame(yBytes: ByteArray, width: Int, height: Int): String? {
        // 1. Center crop (fast & sharp for viewfinder area)
        val cropSize = (minOf(width, height) * 0.78f).toInt().coerceAtLeast(160)
        val left = ((width - cropSize) / 2).coerceAtLeast(0)
        val top = ((height - cropSize) / 2).coerceAtLeast(0)
        val cw = minOf(cropSize, width - left)
        val ch = minOf(cropSize, height - top)

        val cropSource = PlanarYUVLuminanceSource(yBytes, width, height, left, top, cw, ch, false)
        tryDecodeSource(cropSource)?.let { return it }

        // 2. Full frame fallback (handles close-up or off-center QR codes)
        val fullSource = PlanarYUVLuminanceSource(yBytes, width, height, 0, 0, width, height, false)
        return tryDecodeSource(fullSource)
    }

    private fun tryDecodeSource(source: com.google.zxing.LuminanceSource): String? {
        val candidates = listOf(
            BinaryBitmap(HybridBinarizer(source)),
            BinaryBitmap(HybridBinarizer(source.invert())),
            BinaryBitmap(GlobalHistogramBinarizer(source))
        )
        for (bmp in candidates) {
            try {
                val res = qrReader.decodeWithState(bmp)
                if (!res?.text.isNullOrBlank()) {
                    return res.text
                }
            } catch (_: Throwable) {
                // Not found in this pass
            } finally {
                qrReader.reset()
            }
        }
        return null
    }

    private fun decodeQrFromGalleryUri(uri: Uri) {
        if (analysisExecutor.isShutdown) return
        statusText.text = "Распознавание QR-кода из изображения..."
        runCatching {
            analysisExecutor.execute {
            try {
                // Decode bounds first to prevent OOM on high-MP photos
                val boundsOpts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, boundsOpts) }
                val maxDim = maxOf(boundsOpts.outWidth, boundsOpts.outHeight)
                var sampleSize = 1
                while (maxDim / sampleSize > 2048) {
                    sampleSize *= 2
                }
                val decodeOpts = BitmapFactory.Options().apply {
                    inSampleSize = sampleSize
                    inPreferredConfig = Bitmap.Config.ARGB_8888
                }
                val bmp = contentResolver.openInputStream(uri)?.use {
                    BitmapFactory.decodeStream(it, null, decodeOpts)
                } ?: throw IllegalStateException("Не удалось прочитать изображение")

                val w = bmp.width
                val h = bmp.height
                val pixels = IntArray(w * h)
                bmp.getPixels(pixels, 0, w, 0, 0, w, h)
                bmp.recycle()

                val source = RGBLuminanceSource(w, h, pixels)
                val text = tryDecodeSource(source)
                if (!text.isNullOrBlank()) {
                    deliverQrText(text.trim())
                } else {
                    runOnUiThread {
                        statusText.text = "QR-код на выбранном изображении не найден. Попробуйте другое фото."
                        Toast.makeText(this, "QR-код не обнаружен на фото", Toast.LENGTH_SHORT).show()
                    }
                }
            } catch (e: Throwable) {
                runOnUiThread {
                    statusText.text = "Ошибка чтения фото: ${e.message}"
                }
            }
            }
        }
    }

    private fun deliverQrText(text: String) {
        if (!deliveredResult.compareAndSet(false, true)) return
        runOnUiThread {
            runCatching { overlayView.performHapticFeedback(HapticFeedbackConstants.CONFIRM) }
            val data = Intent().apply {
                putExtra(EXTRA_QR_TEXT, text)
            }
            setResult(Activity.RESULT_OK, data)
            finish()
        }
    }

    private class ScannerOverlayView(context: Context) : View(context) {
        private val scrimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#99090D16")
        }
        private val clearPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
        }
        private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.parseColor("#5522D3EE")
            strokeWidth = 3f
        }
        private val cornerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.parseColor("#22D3EE")
            strokeWidth = 9f
            strokeCap = Paint.Cap.ROUND
        }
        private val laserPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.parseColor("#CC22D3EE")
            strokeWidth = 5f
        }
        private val frameRect = RectF()
        private var laserPhase = 0f
        private var laserDir = 1f

        init {
            setLayerType(LAYER_TYPE_SOFTWARE, null)
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val w = width.toFloat()
            val h = height.toFloat()
            val boxSize = (minOf(w, h) * 0.68f).coerceIn(220f, 760f)
            val left = (w - boxSize) / 2f
            val top = (h - boxSize) / 2f - h * 0.04f
            frameRect.set(left, top, left + boxSize, top + boxSize)

            // Darken outside of frame
            canvas.drawRect(0f, 0f, w, h, scrimPaint)
            canvas.drawRoundRect(frameRect, 28f, 28f, clearPaint)
            canvas.drawRoundRect(frameRect, 28f, 28f, borderPaint)

            // Cyan corner accents
            val cLen = boxSize * 0.14f
            val l = frameRect.left
            val t = frameRect.top
            val r = frameRect.right
            val b = frameRect.bottom
            // Top-left
            canvas.drawLine(l, t + cLen, l, t + 12f, cornerPaint)
            canvas.drawLine(l + 12f, t, l + cLen, t, cornerPaint)
            // Top-right
            canvas.drawLine(r - cLen, t, r - 12f, t, cornerPaint)
            canvas.drawLine(r, t + 12f, r, t + cLen, cornerPaint)
            // Bottom-left
            canvas.drawLine(l, b - cLen, l, b - 12f, cornerPaint)
            canvas.drawLine(l + 12f, b, l + cLen, b, cornerPaint)
            // Bottom-right
            canvas.drawLine(r - cLen, b, r - 12f, b, cornerPaint)
            canvas.drawLine(r, b - cLen, r, b - 12f, cornerPaint)

            // Animated horizontal scan beam
            laserPhase += 0.018f * laserDir
            if (laserPhase >= 1f) {
                laserPhase = 1f
                laserDir = -1f
            } else if (laserPhase <= 0f) {
                laserPhase = 0f
                laserDir = 1f
            }
            val ly = t + 24f + (boxSize - 48f) * laserPhase
            canvas.drawLine(l + 20f, ly, r - 20f, ly, laserPaint)
            postInvalidateOnAnimation()
        }
    }
}

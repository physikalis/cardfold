package de.physikalis.cardfold.rs

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.ImageReader
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.widget.FrameLayout
import android.widget.TextView
import java.util.concurrent.atomic.AtomicBoolean

/**
 * QR-Code der Kopplung scannen: Kamera2-Vorschau, Graustufenbild an den Rust-Kern (rqrr).
 * Kein Netz, keine Bibliothek von außen; Bilder werden nicht gespeichert.
 */
class ScanActivity : Activity() {
    private var camera: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var reader: ImageReader? = null
    private val thread = HandlerThread("scan").apply { start() }
    private val handler = Handler(thread.looper)
    private val busy = AtomicBoolean(false)
    private val done = AtomicBoolean(false)
    private lateinit var preview: TextureView
    private lateinit var hint: TextView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preview = TextureView(this)
        hint = TextView(this).apply {
            text = "QR-Code vom anderen Gerät in den Rahmen halten"
            setTextColor(Color.WHITE); setBackgroundColor(0x99000000.toInt()); textSize = 16f
            setPadding(32, 24, 32, 24); gravity = Gravity.CENTER
        }
        val root = FrameLayout(this)
        root.addView(preview, FrameLayout.LayoutParams(-1, -1))
        root.addView(hint, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        setContentView(root)
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) waitForSurface()
        else requestPermissions(arrayOf(Manifest.permission.CAMERA), 1)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) waitForSurface()
        else finishWith(null, "Ohne Kamera bitte den Code eintippen.")
    }

    private fun waitForSurface() {
        if (preview.isAvailable) open()
        else preview.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(s: SurfaceTexture, w: Int, h: Int) = open()
            override fun onSurfaceTextureSizeChanged(s: SurfaceTexture, w: Int, h: Int) {}
            override fun onSurfaceTextureDestroyed(s: SurfaceTexture) = true
            override fun onSurfaceTextureUpdated(s: SurfaceTexture) {}
        }
    }

    @Suppress("MissingPermission")
    private fun open() {
        val cm = getSystemService(CameraManager::class.java)
        val id = cm.cameraIdList.firstOrNull { cm.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK }
            ?: cm.cameraIdList.firstOrNull() ?: return finishWith(null, "Keine Kamera gefunden")
        val (w, h) = 1280 to 720
        reader = ImageReader.newInstance(w, h, ImageFormat.YUV_420_888, 2).apply {
            setOnImageAvailableListener({ r ->
                val img = r.acquireLatestImage() ?: return@setOnImageAvailableListener
                if (done.get() || !busy.compareAndSet(false, true)) { img.close(); return@setOnImageAvailableListener }
                val plane = img.planes[0]
                val buf = plane.buffer
                val bytes = ByteArray(buf.remaining()).also { buf.get(it) }
                val (iw, ih, stride) = Triple(img.width, img.height, plane.rowStride)
                img.close()
                val text = try { Native.decodeQr(bytes, iw, ih, stride) } catch (_: Throwable) { null }
                busy.set(false)
                if (text != null && text.startsWith("cardfold-pair:") && done.compareAndSet(false, true)) runOnUiThread { finishWith(text, null) }
            }, handler)
        }
        preview.surfaceTexture?.setDefaultBufferSize(w, h)
        cm.openCamera(id, object : CameraDevice.StateCallback() {
            override fun onOpened(c: CameraDevice) {
                camera = c
                val targets = listOf(Surface(preview.surfaceTexture), reader!!.surface)
                @Suppress("DEPRECATION")
                c.createCaptureSession(targets, object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(s: CameraCaptureSession) {
                        session = s
                        val req = c.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                            targets.forEach { addTarget(it) }
                            set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                        }.build()
                        s.setRepeatingRequest(req, null, handler)
                    }
                    override fun onConfigureFailed(s: CameraCaptureSession) { finishWith(null, "Kamera ließ sich nicht starten") }
                }, handler)
            }
            override fun onDisconnected(c: CameraDevice) { c.close() }
            override fun onError(c: CameraDevice, e: Int) { c.close(); runOnUiThread { finishWith(null, "Kamerafehler $e") } }
        }, handler)
    }

    private fun finishWith(text: String?, error: String?) {
        setResult(RESULT_OK, Intent().putExtra("text", text).putExtra("error", error))
        finish()
    }

    override fun onDestroy() {
        try { session?.close(); camera?.close(); reader?.close() } catch (_: Exception) {}
        thread.quitSafely()
        super.onDestroy()
    }
}

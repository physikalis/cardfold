package de.physikalis.cardfold.rs

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.SurfaceTexture
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.ImageReader
import android.nfc.NfcAdapter
import android.nfc.Tag
import android.nfc.tech.IsoDep
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Kamera bzw. NFC für den Rust-Kern; Bilder werden nicht gespeichert, kein Netz, keine Bibliothek von außen.
 * Modus (Intent-Extra „mode“):
 *  - „pair“ (Standard): QR-Code der Kopplung (cardfold-pair:…), Antwort über nativeScanResult;
 *  - „qr“: beliebiger QR-Code (WLAN-Teilen-QR, Empfangs-QR), optional nur mit Präfix „extra“ (z. B. „WIFI:“);
 *    weitere Zeilen in „extra“ sind schon gelesene Codes, die übersprungen werden (mehrteiliger Export aus
 *    Google Authenticator: die Kamera sucht nach dem ersten Code gleich den nächsten);
 *  - „code“: QR- oder Strichcode einer Kunden- bzw. Mitgliedskarte (EAN, UPC, Code 128, Code 39); Antwort
 *    „Art\nInhalt“, erkannt im Rust-Kern (rxing), EAN/UPC nur mit stimmender Prüfziffer;
 *  - „mrz“: maschinenlesbare Zone; jedes Bild (Y-Ebene) geht an den Rust-Kern, der erst antwortet, wenn
 *    mehrere Bilder übereinstimmen und alle Prüfziffern stimmen;
 *  - „chip“: Pass bzw. Ausweis per NFC (IsoDep); „extra“ = „Nummer|JJMMTT|JJMMTT“ oder „CAN|123456“ (auch für
 *    Anfragen eines gekoppelten PCs). Kotlin reicht nur die APDUs durch, PACE/BAC und Secure Messaging rechnet
 *    der Rust-Kern (src/pass_chip.rs).
 * Hinweistexte kommen übersetzt aus dem Rust-Kern („hint“, „hint2“, „err“).
 */
class ScanActivity : Activity(), NfcAdapter.ReaderCallback {
    private var camera: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var reader: ImageReader? = null
    private val thread = HandlerThread("scan").apply { start() }
    private val handler = Handler(thread.looper)
    private val busy = AtomicBoolean(false)
    private val done = AtomicBoolean(false)
    private lateinit var preview: TextureView
    private lateinit var hint: TextView
    private var mode = "pair"
    private var extra = ""
    private var skip: Set<String> = emptySet()
    private var hint2 = ""
    private var errText = ""
    private var nfc: NfcAdapter? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) // Bildschirm bleibt an, solange die Kamera sucht
        mode = intent.getStringExtra("mode") ?: "pair"
        extra = intent.getStringExtra("extra") ?: ""
        if (mode == "qr" && extra.contains('\n')) {
            val zeilen = extra.split('\n')
            extra = zeilen.first()
            skip = zeilen.drop(1).filter { it.isNotEmpty() }.toSet()
        }
        hint2 = intent.getStringExtra("hint2") ?: ""
        errText = intent.getStringExtra("err") ?: ""
        val root = FrameLayout(this)
        hint = TextView(this).apply {
            text = intent.getStringExtra("hint") ?: T.t(this@ScanActivity, "andKtScanPairHint")
            setTextColor(Color.WHITE); setBackgroundColor(0x99000000.toInt()); textSize = 16f
            setPadding(32, 24, 32, 24); gravity = Gravity.CENTER
        }
        if (mode == "chip") {
            // NFC: kein Kamerabild, nur der Hinweis in der Mitte
            root.setBackgroundColor(0xFF1A1C1C.toInt())
            hint.textSize = 20f
            hint.setBackgroundColor(Color.TRANSPARENT)
            root.addView(hint, FrameLayout.LayoutParams(-1, -2, Gravity.CENTER))
            setContentView(root)
            nfc = NfcAdapter.getDefaultAdapter(this)
            if (nfc == null) finishWith(null, errText.ifEmpty { T.t(this, "andKtNfcMissing") })
            return
        }
        preview = TextureView(this)
        root.addView(preview, FrameLayout.LayoutParams(-1, -1))
        if (mode == "mrz") {
            Native.resetMrz()
            // Rahmen als Zielhilfe: breit und flach wie die MRZ
            val frame = View(this).apply {
                background = GradientDrawable().apply { setStroke(6, Color.WHITE); cornerRadius = 24f; setColor(Color.TRANSPARENT) }
            }
            val dm = resources.displayMetrics
            root.addView(frame, FrameLayout.LayoutParams((dm.widthPixels * 0.9).toInt(), (dm.widthPixels * 0.9 * 0.22).toInt(), Gravity.CENTER))
            if (hint2.isNotEmpty()) hint.text = "${hint.text}\n$hint2"
        }
        root.addView(hint, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        setContentView(root)
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) waitForSurface()
        else requestPermissions(arrayOf(Manifest.permission.CAMERA), 1)
    }

    override fun onResume() {
        super.onResume()
        if (mode == "chip") {
            val opts = Bundle().apply { putInt(NfcAdapter.EXTRA_READER_PRESENCE_CHECK_DELAY, 1000) }
            nfc?.enableReaderMode(this, this,
                NfcAdapter.FLAG_READER_NFC_A or NfcAdapter.FLAG_READER_NFC_B or NfcAdapter.FLAG_READER_SKIP_NDEF_CHECK, opts)
        }
    }

    override fun onPause() {
        if (mode == "chip") try { nfc?.disableReaderMode(this) } catch (_: Exception) {}
        super.onPause()
    }

    /** NFC-Faden: Pass erkannt. Rust liest über IsoDep.transceive (BAC, Secure Messaging, DG1, DG2). */
    override fun onTagDiscovered(tag: Tag) {
        val iso = IsoDep.get(tag) ?: return
        if (!busy.compareAndSet(false, true)) return
        runOnUiThread { if (hint2.isNotEmpty()) hint.text = hint2 }
        val json = try {
            iso.connect()
            iso.timeout = 5000
            Native.readChip(iso, extra)
        } catch (e: Exception) {
            "{\"error\":\"chipErrLink\",\"detail\":\"${e.javaClass.simpleName}\"}"
        } finally {
            try { iso.close() } catch (_: Exception) {}
        }
        if (done.compareAndSet(false, true)) runOnUiThread { finishWith(json, null) }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) waitForSurface()
        else finishWith(null, errText.ifEmpty { T.t(this, "andKtCameraDeniedCode") })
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

    /** Ergebnis eines Kamerabilds im jeweiligen Modus; null = weitersuchen. */
    private fun decode(bytes: ByteArray, w: Int, h: Int, stride: Int): String? = when (mode) {
        "mrz" -> Native.readMrz(bytes, w, h, stride)
        "qr" -> Native.decodeQr(bytes, w, h, stride)?.takeIf { (extra.isEmpty() || it.startsWith(extra, ignoreCase = true)) && it !in skip }
        "code" -> Native.decodeCode(bytes, w, h, stride)
        else -> Native.decodeQr(bytes, w, h, stride)?.takeIf { it.startsWith("cardfold-pair:") }
    }

    @Suppress("MissingPermission")
    private fun open() {
        val cm = getSystemService(CameraManager::class.java)
        val id = cm.cameraIdList.firstOrNull { cm.getCameraCharacteristics(it).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK }
            ?: cm.cameraIdList.firstOrNull() ?: return finishWith(null, errText.ifEmpty { T.t(this, "andKtNoCamera") })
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
                val text = try { decode(bytes, iw, ih, stride) } catch (_: Throwable) { null }
                busy.set(false)
                if (text != null && done.compareAndSet(false, true)) runOnUiThread { finishWith(text, null) }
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
                    override fun onConfigureFailed(s: CameraCaptureSession) { finishWith(null, errText.ifEmpty { T.t(this@ScanActivity, "andKtCameraStartFailed") }) }
                }, handler)
            }
            override fun onDisconnected(c: CameraDevice) { c.close() }
            override fun onError(c: CameraDevice, e: Int) { c.close(); runOnUiThread { finishWith(null, errText.ifEmpty { T.t(this@ScanActivity, "andKtCameraError", "code" to e) }) } }
        }, handler)
    }

    private fun finishWith(text: String?, error: String?) {
        setResult(RESULT_OK, Intent().putExtra("text", text).putExtra("error", error).putExtra("mode", mode))
        finish()
    }

    override fun onDestroy() {
        try { session?.close(); camera?.close(); reader?.close() } catch (_: Exception) {}
        thread.quitSafely()
        super.onDestroy()
    }
}

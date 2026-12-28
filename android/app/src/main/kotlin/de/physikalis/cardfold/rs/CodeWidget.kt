package de.physikalis.cardfold.rs

import android.app.Activity
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.RemoteViews
import android.widget.TextView
import org.json.JSONObject
import java.io.File

/**
 * Code einer Karte dauerhaft auf dem Startbildschirm. Bild und Beschreibung legt widget.rs ab
 * (filesDir/widget/<token>.png und .json); hier steht nur, welches Widget welches Token zeigt.
 */
class CodeWidget : AppWidgetProvider() {
    companion object {
        private const val ANGELEGT = "de.physikalis.cardfold.WIDGET_ANGELEGT"
        private const val TOKEN = "token"
        /** So lange darf die Rückfrage des Startbildschirms offen bleiben, bevor ein Bild ohne Widget gelöscht wird. */
        private const val WARTEZEIT = 10 * 60 * 1000L

        private fun prefs(c: Context) = c.getSharedPreferences("code_widget", Context.MODE_PRIVATE)
        private fun ordner(c: Context) = File(c.filesDir, "widget")
        private fun gueltig(token: String) = token.isNotEmpty() && token.all { it.isLetterOrDigit() }
        fun token(c: Context, id: Int): String = prefs(c).getString("$id", "")!!.takeIf { gueltig(it) } ?: ""
        fun bild(c: Context, token: String) = File(ordner(c), "$token.png").takeIf { token.isNotEmpty() && it.exists() }?.let { BitmapFactory.decodeFile(it.path) }
        fun name(c: Context, token: String): String =
            try { JSONObject(File(ordner(c), "$token.json").readText()).optString("name") } catch (_: Exception) { "" }

        /** Android bitten, ein Widget für dieses Bild anzulegen; false, wenn der Startbildschirm das nicht kann. */
        fun anlegen(c: Context, token: String): Boolean {
            val am = c.getSystemService(AppWidgetManager::class.java) ?: return false
            if (!gueltig(token) || !am.isRequestPinAppWidgetSupported) return false
            // Android trägt die Nummer des neuen Widgets in den Intent ein, deshalb veränderbar.
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
            val i = Intent(c, CodeWidget::class.java).setAction(ANGELEGT).setData(Uri.parse("code:$token")).putExtra(TOKEN, token)
            return am.requestPinAppWidget(ComponentName(c, CodeWidget::class.java), null, PendingIntent.getBroadcast(c, 0, i, flags))
        }

        /** Alle Widgets neu zeichnen und Bilder ohne Widget löschen. */
        fun alle(c: Context) {
            val am = c.getSystemService(AppWidgetManager::class.java) ?: return
            for (id in am.getAppWidgetIds(ComponentName(c, CodeWidget::class.java))) zeichnen(c, am, id)
            aufraeumen(c)
        }

        private fun aufraeumen(c: Context) {
            val benutzt = prefs(c).all.values.toSet()
            ordner(c).listFiles()?.forEach { f ->
                if (f.nameWithoutExtension !in benutzt && System.currentTimeMillis() - f.lastModified() > WARTEZEIT) f.delete()
            }
        }

        private fun zeichnen(c: Context, am: AppWidgetManager, id: Int) {
            val token = token(c, id)
            val b = bild(c, token)
            val v = RemoteViews(c.packageName, R.layout.code_widget)
            v.setViewVisibility(R.id.bild, if (b != null) View.VISIBLE else View.GONE)
            v.setInt(R.id.text, "setMaxLines", if (b != null) 1 else 8)
            val i: Intent
            if (b != null) {
                val name = name(c, token)
                v.setImageViewBitmap(R.id.bild, b)
                v.setContentDescription(R.id.bild, name)
                v.setTextViewText(R.id.text, name)
                i = Intent(c, CodeWidgetActivity::class.java).putExtra(TOKEN, token)
            } else {
                v.setTextViewText(R.id.text, T.t(c, if (token.isEmpty()) "widgetEmpty" else "widgetGone"))
                i = Intent(c, MainActivity::class.java)
            }
            i.setData(Uri.parse("code:$id")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            v.setOnClickPendingIntent(R.id.flaeche, PendingIntent.getActivity(c, id, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE))
            am.updateAppWidget(id, v)
        }
    }

    override fun onUpdate(c: Context, am: AppWidgetManager, ids: IntArray) { for (id in ids) zeichnen(c, am, id) }

    override fun onDeleted(c: Context, ids: IntArray) {
        val e = prefs(c).edit()
        for (id in ids) {
            val token = token(c, id)
            if (token.isNotEmpty()) ordner(c).listFiles()?.filter { it.nameWithoutExtension == token }?.forEach { it.delete() }
            e.remove("$id")
        }
        e.commit()
        aufraeumen(c)
    }

    override fun onReceive(c: Context, i: Intent) {
        if (i.action != ANGELEGT) { super.onReceive(c, i); return }
        val id = i.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        val token = i.getStringExtra(TOKEN) ?: return
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID || !gueltig(token)) return
        prefs(c).edit().putString("$id", token).commit()
        c.getSystemService(AppWidgetManager::class.java)?.let { zeichnen(c, it, id) }
    }
}

/** Widget angetippt: Code groß auf weißem Grund, volle Helligkeit, Bildschirm bleibt an. Antippen schließt. */
class CodeWidgetActivity : Activity() {
    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        zeigen(intent)
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        zeigen(i)
    }

    private fun zeigen(i: Intent) {
        val token = i.getStringExtra("token") ?: ""
        val b = CodeWidget.bild(this, token)
        if (b == null) { finish(); return }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        window.attributes = window.attributes.apply { screenBrightness = 1f }
        window.statusBarColor = Color.WHITE
        window.navigationBarColor = Color.WHITE
        val rand = (20 * resources.displayMetrics.density).toInt()
        val name = CodeWidget.name(this, token)
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.WHITE)
            setPadding(rand, rand, rand, rand)
            fitsSystemWindows = true
            addView(TextView(context).apply { text = name; textSize = 22f; setTextColor(Color.rgb(27, 31, 35)); gravity = Gravity.CENTER },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            addView(ImageView(context).apply { setImageBitmap(b); adjustViewBounds = true; scaleType = ImageView.ScaleType.FIT_CENTER; contentDescription = name },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = rand })
            setOnClickListener { finish() }
        })
    }
}

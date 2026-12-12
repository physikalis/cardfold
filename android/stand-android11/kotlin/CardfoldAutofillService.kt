package de.physikalis.cardfold.rs

import android.app.PendingIntent
import android.app.assist.AssistStructure
import android.content.Intent
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.FillResponse
import android.service.autofill.SaveCallback
import android.service.autofill.SaveRequest
import android.text.InputType
import android.util.Log
import android.view.View
import android.view.autofill.AutofillId
import android.widget.RemoteViews

/** Findet Benutzer- und Passwortfeld; das Ausfüllen selbst geschieht erst nach Fingerabdruck in AutofillAuthActivity. */
class CardfoldAutofillService : AutofillService() {

    class Fields { var user: AutofillId? = null; var password: AutofillId? = null; var lastText: AutofillId? = null; var domain: String? = null }

    private fun walk(n: AssistStructure.ViewNode, f: Fields) {
        n.webDomain?.let { if (it.isNotEmpty()) f.domain = it }
        val hints = n.autofillHints?.map { it.lowercase() } ?: emptyList()
        val idEntry = (n.idEntry ?: "").lowercase()
        val hint = (n.hint ?: "").lowercase()
        val cls = n.inputType and InputType.TYPE_MASK_CLASS
        val variation = n.inputType and InputType.TYPE_MASK_VARIATION
        val htmlPw = n.htmlInfo?.attributes?.any { it.first == "type" && it.second == "password" } == true
        val isPw = hints.any { "password" in it } || htmlPw || (cls == InputType.TYPE_CLASS_TEXT && variation in listOf(
            InputType.TYPE_TEXT_VARIATION_PASSWORD, InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD, InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD))
        val isUser = !isPw && (hints.any { "user" in it || "email" in it || "login" in it } ||
            variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS ||
            listOf("user", "mail", "login", "benutzer").any { it in idEntry || it in hint })
        val id = n.autofillId
        if (id != null && n.autofillType == View.AUTOFILL_TYPE_TEXT) {
            when {
                isPw && f.password == null -> { f.password = id; if (f.user == null) f.user = f.lastText }
                isUser && f.user == null -> f.user = id
                !isPw && f.password == null -> f.lastText = id
            }
        }
        for (i in 0 until n.childCount) walk(n.getChildAt(i), f)
    }

    override fun onFillRequest(request: FillRequest, cancel: CancellationSignal, callback: FillCallback) {
        val st = request.fillContexts.last().structure
        val pkg = st.activityComponent.packageName
        if (pkg == packageName) { callback.onSuccess(null); return }
        val f = Fields()
        for (i in 0 until st.windowNodeCount) walk(st.getWindowNodeAt(i).rootViewNode, f)
        val pw = f.password
        if (pw == null) { callback.onSuccess(null); return }
        val ids = listOfNotNull(f.user, pw).toTypedArray()
        Log.i("cardfold", "Autofill-Anfrage: $pkg, Domain ${f.domain}, Benutzerfeld ${f.user != null}")
        val intent = Intent(this, AutofillAuthActivity::class.java)
            .putExtra("ids", ids)
            .putExtra("pkg", pkg)
            .putExtra("domain", f.domain ?: "")
            .putExtra("hasUser", f.user != null)
        val pi = PendingIntent.getActivity(this, 1, intent,
            PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val rv = RemoteViews(packageName, android.R.layout.simple_list_item_1).apply {
            setTextViewText(android.R.id.text1, "Cardfold entsperren")
        }
        callback.onSuccess(FillResponse.Builder().setAuthentication(ids, pi.intentSender, rv).build())
    }

    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) { callback.onSuccess() }
}

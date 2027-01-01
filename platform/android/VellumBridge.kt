// Reusable Vellum Android bridge for `GameActivity` / `ComponentActivity` apps.
//
// Integration:
// 1. Copy this file into your Android app source tree and update the `package` declaration below
//    to match your application package (e.g. `package com.example.myapp`).
// 2. Construct `val vellumBridge = VellumBridge(this)` during `Activity.onCreate` BEFORE
//    `Activity` enters `STARTED` (so ActivityResultContracts register cleanly), expose
//    `fun getVellumBridge(): VellumBridge = vellumBridge` on your `GameActivity`, and call
//    `vellumBridge.attach()` in `onCreate` and `vellumBridge.onResume()`/`onPause()`/
//    `onConfigurationChanged(newConfig)` from your Activity lifecycle overrides.
// 3. In Rust, initialize with:
//    `vellum_platform::android::init(&android_app, AndroidBridgeConfig::new("com.example.myapp.VellumBridge", "myapp").with_activity_bridge_getter("getVellumBridge"))`
//    `vellum-platform` binds all `external fun` native methods dynamically via JNI `RegisterNatives`
//    so zero package names are hardcoded in Rust.

// CHANGE THIS PACKAGE TO MATCH YOUR ANDROID APPLICATION ID:
package dev.vellum.bridge

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.provider.Settings
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.HapticFeedbackConstants
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.MimeTypeMap
import android.widget.EditText
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * Reusable Android OS integration bridge paired with `crates/vellum-platform/src/android.rs`.
 *
 * Covers clipboard (text, images, file URIs), Storage Access Framework file/folder/save pickers,
 * haptic feedback, hidden-EditText IME soft keyboard + cursor sync, smooth WindowInsets safe-area
 * and IME reporting, notifications, dark/high-contrast/reduced-motion queries, and `moveTaskToBack`.
 */
class VellumBridge(
    private val activity: ComponentActivity,
    private val notificationChannelId: String = DEFAULT_CHANNEL_ID,
    private val notificationChannelName: String = "General Notifications",
    private val silentChannelId: String = SILENT_CHANNEL_ID,
    private val silentChannelName: String = "Silent Notifications",
    private val fileProviderAuthority: String = "${activity.packageName}.fileprovider",
) {
    companion object {
        private const val DEFAULT_CHANNEL_ID = "vellum_general"
        private const val SILENT_CHANNEL_ID = "vellum_silent"
        private const val MAX_STAGED_FILE_BYTES = 256L * 1024L * 1024L

        // SoftInputMode discriminants matching `vellum_platform::SoftInputMode`
        private const val INPUT_MODE_TEXT = 0
        private const val INPUT_MODE_CHAT = 1
        private const val INPUT_MODE_CODE = 2
        private const val INPUT_MODE_PASSWORD = 3
        private const val INPUT_MODE_URL = 4
        private const val INPUT_MODE_SEARCH = 5
        private const val INPUT_MODE_NUMERIC = 6

        // HapticKind discriminants matching `vellum_platform::HapticKind`
        private const val HAPTIC_TAP = 0
        private const val HAPTIC_HEAVY = 1
        private const val HAPTIC_CONFIRM = 2
        private const val HAPTIC_REJECT = 3
        private const val HAPTIC_SELECTION = 4

        // ColorScheme codes matching `vellum_platform::android::color_scheme_from_code`
        private const val SCHEME_DARK = 0
        private const val SCHEME_LIGHT = 1
        private const val SCHEME_HIGH_CONTRAST = 2
    }

    // ── Native callbacks bound dynamically by `vellum_platform::android::init` ──
    private external fun nativeOnBackPressed()
    private external fun nativeOnInsetsChanged(
        top: Float,
        right: Float,
        bottom: Float,
        left: Float,
        keyboardBottom: Float,
    )
    private external fun nativeOnTextChanged(text: String, selStart: Int, selEnd: Int)
    private external fun nativeOnImeAction()
    private external fun nativeOnFilesPicked(pathsNewline: String)
    private external fun nativeOnFolderPicked(path: String)
    private external fun nativeOnFileSaved(path: String)
    private external fun nativeOnColorSchemeChanged(code: Int)
    private external fun nativeOnLifecycleChanged(resumed: Boolean)

    private var hiddenInput: EditText? = null
    private var suppressTextWatcher: Boolean = false
    private var lastColorScheme: Int = -1
    private var currentInputMode: Int = INPUT_MODE_TEXT

    private var singleDocLauncher: ActivityResultLauncher<Array<String>>? = null
    private var multiDocLauncher: ActivityResultLauncher<Array<String>>? = null
    private var folderLauncher: ActivityResultLauncher<Uri?>? = null
    private var saveDocLauncher: ActivityResultLauncher<String>? = null

    private val backCallback = object : OnBackPressedCallback(true) {
        override fun handleOnBackPressed() {
            safeNative { nativeOnBackPressed() }
        }
    }

    /**
     * Registers ActivityResult launchers, WindowInsets listeners, hidden IME EditText,
     * back-button callback, and notification channels. Call from `Activity.onCreate`.
     */
    fun attach() {
        registerActivityResultLaunchers()
        ensureNotificationChannels()

        val root = activity.findViewById<View>(android.R.id.content)
        if (root != null) {
            installInsetsBridge(root)
            attachHiddenInput(root)
            root.post { ViewCompat.requestApplyInsets(root) }
        }
        activity.onBackPressedDispatcher.addCallback(activity, backCallback)
        lastColorScheme = getSystemColorScheme()
    }

    /** Detaches back-button handling and removes the hidden IME view. Call from `Activity.onDestroy`. */
    fun detach() {
        backCallback.remove()
        hiddenInput?.let { et ->
            (et.parent as? ViewGroup)?.removeView(et)
        }
        hiddenInput = null
    }

    /** Forward from `Activity.onResume`. */
    fun onResume() {
        safeNative { nativeOnLifecycleChanged(true) }
        dispatchColorSchemeIfChanged()
    }

    /** Forward from `Activity.onPause`. */
    fun onPause() {
        safeNative { nativeOnLifecycleChanged(false) }
    }

    /** Forward from `Activity.onConfigurationChanged`. */
    fun onConfigurationChanged(@Suppress("UNUSED_PARAMETER") newConfig: Configuration) {
        dispatchColorSchemeIfChanged()
    }

    private fun dispatchColorSchemeIfChanged() {
        val current = getSystemColorScheme()
        if (current != lastColorScheme) {
            lastColorScheme = current
            safeNative { nativeOnColorSchemeChanged(current) }
        }
    }

    private fun registerActivityResultLaunchers() {
        singleDocLauncher = activity.registerForActivityResult(
            ActivityResultContracts.OpenDocument()
        ) { uri ->
            if (uri == null) {
                safeNative { nativeOnFilesPicked("") }
                return@registerForActivityResult
            }
            Thread {
                val staged = stageContentUriToCache(uri, "pick")
                safeNative { nativeOnFilesPicked(staged ?: "") }
            }.start()
        }

        multiDocLauncher = activity.registerForActivityResult(
            ActivityResultContracts.OpenMultipleDocuments()
        ) { uris ->
            if (uris.isNullOrEmpty()) {
                safeNative { nativeOnFilesPicked("") }
                return@registerForActivityResult
            }
            Thread {
                val paths = uris.mapNotNull { stageContentUriToCache(it, "pick") }
                safeNative { nativeOnFilesPicked(paths.joinToString("\n")) }
            }.start()
        }

        folderLauncher = activity.registerForActivityResult(
            ActivityResultContracts.OpenDocumentTree()
        ) { uri ->
            if (uri != null) {
                try {
                    val flags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
                        Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                    activity.contentResolver.takePersistableUriPermission(uri, flags)
                } catch (_: SecurityException) {
                }
            }
            safeNative { nativeOnFolderPicked(uri?.toString() ?: "") }
        }

        saveDocLauncher = activity.registerForActivityResult(
            ActivityResultContracts.CreateDocument("*/*")
        ) { uri ->
            safeNative { nativeOnFileSaved(uri?.toString() ?: "") }
        }
    }

    private fun installInsetsBridge(root: View) {
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            dispatchInsets(insets)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.setWindowInsetsAnimationCallback(
            root,
            object : WindowInsetsAnimationCompat.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                override fun onProgress(
                    insets: WindowInsetsCompat,
                    runningAnimations: MutableList<WindowInsetsAnimationCompat>,
                ): WindowInsetsCompat {
                    dispatchInsets(insets)
                    return insets
                }
            },
        )
    }

    private fun dispatchInsets(insets: WindowInsetsCompat) {
        val safe = insets.getInsets(
            WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
        )
        val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
        safeNative {
            nativeOnInsetsChanged(
                safe.top.toFloat(),
                safe.right.toFloat(),
                safe.bottom.toFloat(),
                safe.left.toFloat(),
                ime.bottom.toFloat(),
            )
        }
    }

    private inner class SelectionAwareEditText(ctx: Context) : EditText(ctx) {
        override fun onSelectionChanged(selStart: Int, selEnd: Int) {
            super.onSelectionChanged(selStart, selEnd)
            if (!suppressTextWatcher) {
                val txt = text?.toString() ?: ""
                safeNative {
                    nativeOnTextChanged(
                        txt,
                        selStart.coerceIn(0, txt.length),
                        selEnd.coerceIn(0, txt.length),
                    )
                }
            }
        }
    }

    private fun attachHiddenInput(root: View) {
        val vg = root as? ViewGroup ?: return
        val et = SelectionAwareEditText(activity).apply {
            layoutParams = FrameLayout.LayoutParams(1, 1)
            alpha = 0f
            isFocusable = true
            isFocusableInTouchMode = true
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                    if (!suppressTextWatcher) {
                        val txt = s?.toString() ?: ""
                        val s0 = selectionStart.coerceIn(0, txt.length)
                        val s1 = selectionEnd.coerceIn(0, txt.length)
                        safeNative { nativeOnTextChanged(txt, s0, s1) }
                    }
                }
                override fun afterTextChanged(s: Editable?) {}
            })
            setOnEditorActionListener { _, actionId, _ ->
                when (actionId) {
                    EditorInfo.IME_ACTION_SEND,
                    EditorInfo.IME_ACTION_DONE,
                    EditorInfo.IME_ACTION_SEARCH,
                    EditorInfo.IME_ACTION_GO -> {
                        safeNative { nativeOnImeAction() }
                        true
                    }
                    else -> false
                }
            }
        }
        applyInputMode(et, INPUT_MODE_TEXT)
        hiddenInput = et
        vg.addView(et)
    }

    private fun applyInputMode(et: EditText, mode: Int) {
        currentInputMode = mode
        val isMultiline = (mode == INPUT_MODE_CHAT)
        val (type, imeAction) = when (mode) {
            INPUT_MODE_CHAT -> Pair(
                InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                    InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
                    InputType.TYPE_TEXT_FLAG_AUTO_CORRECT or
                    InputType.TYPE_TEXT_FLAG_AUTO_COMPLETE,
                EditorInfo.IME_ACTION_SEND,
            )
            INPUT_MODE_CODE -> Pair(
                InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                    InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
                EditorInfo.IME_ACTION_DONE,
            )
            INPUT_MODE_PASSWORD -> Pair(
                InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                    InputType.TYPE_TEXT_VARIATION_PASSWORD,
                EditorInfo.IME_ACTION_DONE,
            )
            INPUT_MODE_URL -> Pair(
                InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_VARIATION_URI or
                    InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS,
                EditorInfo.IME_ACTION_GO,
            )
            INPUT_MODE_SEARCH -> Pair(
                InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT,
                EditorInfo.IME_ACTION_SEARCH,
            )
            INPUT_MODE_NUMERIC -> Pair(
                InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL,
                EditorInfo.IME_ACTION_DONE,
            )
            else -> Pair(
                InputType.TYPE_CLASS_TEXT or
                    InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
                    InputType.TYPE_TEXT_FLAG_AUTO_CORRECT,
                EditorInfo.IME_ACTION_DONE,
            )
        }
        et.isSingleLine = !isMultiline
        et.inputType = type
        if (isMultiline) {
            et.maxLines = Int.MAX_VALUE
            et.setHorizontallyScrolling(false)
        }
        et.imeOptions = imeAction or EditorInfo.IME_FLAG_NO_EXTRACT_UI
    }

    // ── Methods invoked from Rust via JNI ──

    fun getCacheDirPath(): String = activity.cacheDir.absolutePath

    fun getSmallestScreenWidthDp(): Int = activity.resources.configuration.smallestScreenWidthDp

    fun getIanaTimezone(): String = TimeZone.getDefault().id ?: "UTC"

    fun getDeviceLabel(): String = Build.MODEL?.takeIf { it.isNotBlank() } ?: "Android"

    fun showSoftKeyboard(mode: Int) {
        activity.runOnUiThread {
            val et = hiddenInput ?: return@runOnUiThread
            suppressTextWatcher = true
            applyInputMode(et, mode)
            suppressTextWatcher = false
            et.requestFocus()
            val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.restartInput(et)
            imm?.showSoftInput(et, InputMethodManager.SHOW_IMPLICIT)
        }
    }

    fun syncSoftKeyboardState(text: String, cursorUtf16: Int, mode: Int) {
        activity.runOnUiThread {
            val et = hiddenInput ?: return@runOnUiThread
            val modeChanged = currentInputMode != mode
            val textChanged = et.text?.toString() != text
            val clamped = cursorUtf16.coerceIn(0, text.length)
            val selChanged = et.selectionStart != clamped || et.selectionEnd != clamped
            if (!modeChanged && !textChanged && !selChanged) {
                return@runOnUiThread
            }
            suppressTextWatcher = true
            if (modeChanged) {
                applyInputMode(et, mode)
            }
            if (textChanged) {
                et.setText(text)
            }
            val safePos = clamped.coerceIn(0, et.text?.length ?: 0)
            et.setSelection(safePos, safePos)
            suppressTextWatcher = false
            if (modeChanged) {
                val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                imm?.restartInput(et)
            }
        }
    }

    fun hideSoftKeyboard() {
        activity.runOnUiThread {
            val et = hiddenInput ?: return@runOnUiThread
            val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.hideSoftInputFromWindow(et.windowToken, 0)
            et.clearFocus()
        }
    }

    fun performHaptic(kind: Int) {
        activity.runOnUiThread {
            val constant = when (kind) {
                HAPTIC_TAP -> HapticFeedbackConstants.KEYBOARD_TAP
                HAPTIC_HEAVY -> HapticFeedbackConstants.LONG_PRESS
                HAPTIC_CONFIRM -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    HapticFeedbackConstants.CONFIRM
                } else {
                    HapticFeedbackConstants.KEYBOARD_TAP
                }
                HAPTIC_REJECT -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    HapticFeedbackConstants.REJECT
                } else {
                    HapticFeedbackConstants.LONG_PRESS
                }
                HAPTIC_SELECTION -> HapticFeedbackConstants.CLOCK_TICK
                else -> HapticFeedbackConstants.KEYBOARD_TAP
            }
            activity.window.decorView.performHapticFeedback(constant)
        }
    }

    fun moveToBack() {
        activity.runOnUiThread {
            activity.moveTaskToBack(true)
        }
    }

    fun isReducedMotion(): Boolean {
        return try {
            Settings.Global.getFloat(
                activity.contentResolver,
                Settings.Global.ANIMATOR_DURATION_SCALE,
                1.0f,
            ) == 0.0f
        } catch (_: Exception) {
            false
        }
    }

    fun getSystemColorScheme(): Int {
        val highContrast = try {
            Settings.Secure.getInt(activity.contentResolver, "high_text_contrast_enabled", 0) == 1
        } catch (_: Exception) {
            false
        }
        if (highContrast) {
            return SCHEME_HIGH_CONTRAST
        }
        val nightMask = activity.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK
        return if (nightMask == Configuration.UI_MODE_NIGHT_YES) SCHEME_DARK else SCHEME_LIGHT
    }

    fun openUrl(url: String) {
        activity.runOnUiThread {
            try {
                val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                activity.startActivity(intent)
            } catch (_: Exception) {
            }
        }
    }

    fun getClipboardText(): String {
        val out = AtomicReference("")
        val latch = CountDownLatch(1)
        activity.runOnUiThread {
            try {
                val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val clip = cm?.primaryClip
                if (clip != null && clip.itemCount > 0) {
                    out.set(clip.getItemAt(0).coerceToText(activity)?.toString() ?: "")
                }
            } catch (_: Exception) {
            } finally {
                latch.countDown()
            }
        }
        try {
            latch.await(150, TimeUnit.MILLISECONDS)
        } catch (_: InterruptedException) {
        }
        return out.get() ?: ""
    }

    fun setClipboardText(text: String) {
        activity.runOnUiThread {
            val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText("text", text))
        }
    }

    fun getClipboardImagePath(): String {
        val uriRef = AtomicReference<Uri?>(null)
        val latch = CountDownLatch(1)
        activity.runOnUiThread {
            try {
                val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val clip = cm?.primaryClip
                if (clip != null && clip.itemCount > 0) {
                    val uri = clip.getItemAt(0).uri
                    val mime = uri?.let { activity.contentResolver.getType(it) } ?: ""
                    if (uri != null && mime.startsWith("image/")) {
                        uriRef.set(uri)
                    }
                }
            } catch (_: Exception) {
            } finally {
                latch.countDown()
            }
        }
        try {
            latch.await(200, TimeUnit.MILLISECONDS)
        } catch (_: InterruptedException) {
        }
        val uri = uriRef.get() ?: return ""
        return stageImageUriAsPng(uri) ?: ""
    }

    fun setClipboardImagePath(path: String) {
        activity.runOnUiThread {
            try {
                val file = File(path)
                if (!file.isFile) return@runOnUiThread
                val uri = FileProvider.getUriForFile(activity, fileProviderAuthority, file)
                val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newUri(activity.contentResolver, "image", uri))
            } catch (_: Exception) {
            }
        }
    }

    fun getClipboardFiles(): String {
        val uris = ArrayList<Uri>()
        val latch = CountDownLatch(1)
        activity.runOnUiThread {
            try {
                val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val clip = cm?.primaryClip
                if (clip != null) {
                    for (i in 0 until clip.itemCount) {
                        clip.getItemAt(i)?.uri?.let { uris.add(it) }
                    }
                }
            } catch (_: Exception) {
            } finally {
                latch.countDown()
            }
        }
        try {
            latch.await(200, TimeUnit.MILLISECONDS)
        } catch (_: InterruptedException) {
        }
        if (uris.isEmpty()) return ""
        return uris.mapNotNull { stageContentUriToCache(it, "clip") }.joinToString("\n")
    }

    fun pickFile(extensionsCsv: String, allowMultiple: Boolean) {
        val mimeTypes = extensionsCsvToMimeArray(extensionsCsv)
        activity.runOnUiThread {
            if (allowMultiple) {
                multiDocLauncher?.launch(mimeTypes)
            } else {
                singleDocLauncher?.launch(mimeTypes)
            }
        }
    }

    fun pickFolder() {
        activity.runOnUiThread {
            folderLauncher?.launch(null)
        }
    }

    fun saveFile(defaultName: String, @Suppress("UNUSED_PARAMETER") extensionsCsv: String) {
        val safeName = defaultName.ifBlank { "untitled" }
        activity.runOnUiThread {
            saveDocLauncher?.launch(safeName)
        }
    }

    fun postNotification(id: String, tag: String, title: String, body: String, silent: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        ensureNotificationChannels()
        val channel = if (silent) silentChannelId else notificationChannelId
        val key = id.ifBlank { tag.ifBlank { title } }
        val notifId = (key.hashCode() and 0x7FFF_FFFF).coerceAtLeast(1)
        val builder = NotificationCompat.Builder(activity, channel)
            .setSmallIcon(activity.applicationInfo.icon)
            .setContentTitle(title)
            .setContentText(body)
            .setSilent(silent)
            .setAutoCancel(true)
        try {
            NotificationManagerCompat.from(activity)
                .notify(tag.ifBlank { null }, notifId, builder.build())
        } catch (_: SecurityException) {
        }
    }

    fun clearNotifications(tag: String) {
        val nm = activity.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (tag.isBlank()) {
            nm.cancelAll()
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            for (sbn in nm.activeNotifications) {
                if (sbn.tag == tag) {
                    nm.cancel(sbn.tag, sbn.id)
                }
            }
        } else {
            nm.cancelAll()
        }
    }

    // ── Internal helpers ──

    private fun ensureNotificationChannels() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = activity.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (nm.getNotificationChannel(notificationChannelId) == null) {
            nm.createNotificationChannel(
                NotificationChannel(
                    notificationChannelId,
                    notificationChannelName,
                    NotificationManager.IMPORTANCE_DEFAULT,
                )
            )
        }
        if (nm.getNotificationChannel(silentChannelId) == null) {
            val silentCh = NotificationChannel(
                silentChannelId,
                silentChannelName,
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                setSound(null, null)
                enableVibration(false)
            }
            nm.createNotificationChannel(silentCh)
        }
    }

    private fun extensionsCsvToMimeArray(csv: String): Array<String> {
        val raw = csv.trim()
        if (raw.isEmpty() || raw == "*/*") {
            return arrayOf("*/*")
        }
        val map = MimeTypeMap.getSingleton()
        val mimes = raw.split(',')
            .map { it.trim().trimStart('.').lowercase() }
            .filter { it.isNotEmpty() }
            .mapNotNull { ext -> map.getMimeTypeFromExtension(ext) }
            .distinct()
        return if (mimes.isEmpty()) arrayOf("*/*") else mimes.toTypedArray()
    }

    private fun stageImageUriAsPng(uri: Uri): String? {
        return try {
            val bmp = activity.contentResolver.openInputStream(uri)?.use { stream ->
                BitmapFactory.decodeStream(stream)
            } ?: return null
            val outDir = File(activity.cacheDir, "vellum-clipboard").apply { mkdirs() }
            val outFile = File(outDir, "img-${UUID.randomUUID().toString().take(8)}.png")
            FileOutputStream(outFile).use { fos ->
                bmp.compress(Bitmap.CompressFormat.PNG, 100, fos)
            }
            bmp.recycle()
            outFile.absolutePath
        } catch (_: Exception) {
            null
        }
    }

    private fun stageContentUriToCache(uri: Uri, prefix: String): String? {
        return try {
            var displayName = "$prefix-file"
            activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        val candidate = c.getString(idx)
                        if (!candidate.isNullOrBlank()) {
                            displayName = candidate
                        }
                    }
                }
            }
            val safeName = displayName.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "file" }
            val outDir = File(activity.cacheDir, "vellum-staged").apply { mkdirs() }
            val outFile = File(outDir, "$prefix-${UUID.randomUUID().toString().take(8)}-$safeName")
            var total = 0L
            activity.contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(outFile).use { output ->
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_STAGED_FILE_BYTES) {
                            outFile.delete()
                            return null
                        }
                        output.write(buf, 0, n)
                    }
                }
            } ?: return null
            outFile.absolutePath
        } catch (_: Exception) {
            null
        }
    }

    private inline fun safeNative(block: () -> Unit) {
        try {
            block()
        } catch (_: UnsatisfiedLinkError) {
        } catch (_: Throwable) {
        }
    }
}

/**
 * Per-level deduplication window for `ComponentCallbacks2.onTrimMemory(level)` diagnostics so
 * rapid OS memory-trim bursts do not flood application telemetry.
 */
class VellumTrimMemoryThrottle(private val windowMs: Long = 30_000L) {
    sealed class Decision {
        data class Emit(val level: Int, val suppressed: Int) : Decision()
        object Suppress : Decision()
    }

    private data class Bucket(var lastEmitMs: Long, var suppressed: Int)

    private val buckets = HashMap<Int, Bucket>()

    @Synchronized
    fun record(level: Int, nowMs: Long): Decision {
        val cur = buckets[level]
        if (cur == null) {
            buckets[level] = Bucket(lastEmitMs = nowMs, suppressed = 0)
            return Decision.Emit(level = level, suppressed = 0)
        }
        val elapsed = nowMs - cur.lastEmitMs
        if (elapsed < 0L || elapsed >= windowMs) {
            val prevSuppressed = cur.suppressed
            cur.lastEmitMs = nowMs
            cur.suppressed = 0
            return Decision.Emit(level = level, suppressed = prevSuppressed)
        }
        cur.suppressed += 1
        return Decision.Suppress
    }
}

/**
 * Cooldown guard capping forced `Activity.recreate()` recovery attempts to at most once per
 * `cooldownMs` (default 60s) so persistent graphics/OS faults cannot recreate-loop.
 */
class VellumRecreateCooldown(private val cooldownMs: Long = 60_000L) {
    private var lastRecreateAtMs: Long = Long.MIN_VALUE

    @Synchronized
    fun tryAcquire(nowMs: Long): Boolean {
        if (lastRecreateAtMs != Long.MIN_VALUE) {
            val elapsed = nowMs - lastRecreateAtMs
            if (elapsed >= 0L && elapsed < cooldownMs) {
                return false
            }
        }
        lastRecreateAtMs = nowMs
        return true
    }
}

package com.sqyre.app

import android.Manifest
import android.app.NativeActivity
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.provider.OpenableColumns
import android.util.Log
import android.view.WindowInsets
import java.io.File

/** Hosts the egui UI (Rust `android_main`) and owns the screen-recording and file-picker flows. */
class MainActivity : NativeActivity() {
    private var projectionPending = false
    private var pickId: Int? = null
    private var shown = false

    override fun onCreate(savedInstanceState: Bundle?) {
        SqyreBridge.attach(this)
        super.onCreate(savedInstanceState)
        reportInsets()
        // Quit on the notification of a process that is already gone.
        if (intent?.action == StatusIcon.ACTION_QUIT) finishAndRemoveTask()
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        if (intent?.action == StatusIcon.ACTION_QUIT) SqyreBridge.nativeOnQuitRequested()
    }

    override fun onStart() {
        super.onStart()
        shown = true
        recheckPermissions()
        askForNotifications()
    }

    /** Notifications may have been allowed, or the icon swiped away, since. */
    private fun recheckPermissions() {
        SqyreBridge.nativeOnShellVisible(true)
        StatusIcon.update(this)
    }

    /**
     * Ask, once, for the notifications that Android 13 and later hide the status bar icon without.
     * Not before the accessibility service is on, as there is no icon until then.
     */
    fun askForNotifications() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (!shown || SqyreAccessibilityService.instance == null) return
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED) return
        val asked = getPreferences(MODE_PRIVATE)
        if (asked.getBoolean(ASKED_NOTIFICATIONS, false)) return
        asked.edit().putBoolean(ASKED_NOTIFICATIONS, true).apply()
        requestPermissions(arrayOf(permission), REQUEST_NOTIFICATIONS)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        // The dialog does not stop the activity, so no start follows it.
        if (requestCode == REQUEST_NOTIFICATIONS && shown) recheckPermissions()
    }

    override fun onStop() {
        shown = false
        SqyreBridge.nativeOnShellVisible(false)
        super.onStop()
    }

    /**
     * winit can neither leave nor recreate its event loop, so `NativeActivity.onDestroy` would
     * wait forever for `android_main` to return. End the process instead; when Android is only
     * recreating the activity (a theme overlay or undeclared config change), start a fresh one.
     */
    override fun onDestroy() {
        SqyreBridge.detach(this)
        StatusIcon.hide(this)
        if (!isFinishing) {
            Log.w(TAG, "activity recreated; restarting the process")
            startActivity(Intent.makeRestartActivityTask(componentName))
        }
        Process.killProcess(Process.myPid())
        super.onDestroy()
    }

    /**
     * Forward the system bar, cutout and keyboard insets that overlap the native surface, so egui
     * keeps its panels out of them. The surface fills the window on every version, but only the
     * window's root view hears of the insets on them all: before API 35 it consumes them, and the
     * views inside it are told of none.
     */
    private fun reportInsets() {
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val covered = insets.getInsets(
                    WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime(),
                )
                SqyreBridge.nativeOnInsets(covered.left, covered.top, covered.right, covered.bottom)
            } else {
                // The keyboard is in these because NativeActivity asks for adjustResize.
                @Suppress("DEPRECATION")
                SqyreBridge.nativeOnInsets(
                    insets.systemWindowInsetLeft,
                    insets.systemWindowInsetTop,
                    insets.systemWindowInsetRight,
                    insets.systemWindowInsetBottom,
                )
            }
            view.onApplyWindowInsets(insets)
        }
    }

    /** Show the system consent dialog unless one is already up or recording is running. */
    fun requestProjection() {
        if (projectionPending || ProjectionService.running) return
        projectionPending = true
        val manager = getSystemService(MediaProjectionManager::class.java)
        @Suppress("DEPRECATION")
        startActivityForResult(manager.createScreenCaptureIntent(), REQUEST_PROJECTION)
    }

    /** Open the document picker; a newer pick cancels the unanswered one. */
    fun pickDocument(id: Int, mimeTypes: Array<String>) {
        pickId?.let { SqyreBridge.nativeOnDocumentPicked(it, "") }
        pickId = id
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(if (mimeTypes.size == 1) mimeTypes[0] else "*/*")
        if (mimeTypes.size > 1) intent.putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(intent, REQUEST_PICK_DOCUMENT)
        } catch (e: RuntimeException) {
            Log.w(TAG, "document picker unavailable", e)
            pickId = null
            SqyreBridge.nativeOnDocumentPicked(id, "")
        }
    }

    @Deprecated("NativeActivity has no ActivityResult API")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        when (requestCode) {
            REQUEST_PROJECTION -> {
                projectionPending = false
                if (resultCode == RESULT_OK && data != null) {
                    ProjectionService.start(this, resultCode, data)
                } else {
                    SqyreBridge.nativeOnProjectionStopped()
                }
            }
            REQUEST_PICK_DOCUMENT -> {
                val id = pickId ?: return
                pickId = null
                val uri = data?.data
                if (resultCode != RESULT_OK || uri == null) {
                    SqyreBridge.nativeOnDocumentPicked(id, "")
                    return
                }
                Thread({ SqyreBridge.nativeOnDocumentPicked(id, copyToCache(uri)) }, "sqyre-pick").start()
            }
            else -> {
                @Suppress("DEPRECATION")
                super.onActivityResult(requestCode, resultCode, data)
            }
        }
    }

    /** Copy [uri] into `cache/picked/` so Rust can read it as a file; `""` on failure. */
    private fun copyToCache(uri: Uri): String {
        return try {
            val dir = File(cacheDir, "picked").apply {
                deleteRecursively()
                mkdirs()
            }
            val dest = File(dir, displayName(uri))
            val input = contentResolver.openInputStream(uri) ?: return ""
            input.use { src -> dest.outputStream().use { src.copyTo(it) } }
            dest.absolutePath
        } catch (e: Exception) {
            Log.w(TAG, "copy picked document failed", e)
            ""
        }
    }

    /** Provider display name reduced to a safe file name (keeps the extension). */
    private fun displayName(uri: Uri): String {
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
            ?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        val safe = name?.substringAfterLast('/')?.trim()?.takeIf { it.isNotEmpty() && it != "." && it != ".." }
        return safe ?: "document"
    }

    private companion object {
        const val TAG = "SqyreMain"
        const val REQUEST_PROJECTION = 1
        const val REQUEST_PICK_DOCUMENT = 2
        const val REQUEST_NOTIFICATIONS = 3
        const val ASKED_NOTIFICATIONS = "asked_notifications"
    }
}

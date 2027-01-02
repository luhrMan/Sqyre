package com.sqyre.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap

/**
 * Sqyre's icon in the status bar: one ongoing notification, up while the app and its accessibility
 * service both run. That service keeps the process alive, so this needs no foreground service of
 * its own; while the screen is recorded, [ProjectionService] runs in the foreground under the same
 * notification.
 *
 * Android shows no icon without the user's permission for notifications, and from Android 14 the
 * user can swipe it away. It is back the next time Sqyre comes to the front.
 */
internal object StatusIcon {
    const val NOTIFICATION_ID = 1

    /** The [MainActivity] intent behind Quit. */
    const val ACTION_QUIT = "com.sqyre.app.QUIT"
    private const val CHANNEL_ID = "status"

    private class Texts(val title: String, val quit: String)

    /** Set once the app runs; a service without the app shows nothing. */
    private var texts: Texts? = null
    private var picture: Bitmap? = null

    @Synchronized
    fun show(context: Context, title: String, quit: String) {
        texts = Texts(title, quit)
        update(context)
    }

    @Synchronized
    fun setPicture(context: Context, picture: Bitmap) {
        this.picture = picture
        update(context)
    }

    /** Put the notification up, or take it down, as what runs now asks for. */
    @Synchronized
    fun update(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        val wanted = texts != null && SqyreAccessibilityService.instance != null
        if (wanted || ProjectionService.running) {
            manager.notify(NOTIFICATION_ID, notification(context))
        } else {
            manager.cancel(NOTIFICATION_ID)
        }
    }

    /** The app ends. Android keeps the notification of a process that is gone. */
    @Synchronized
    fun hide(context: Context) {
        texts = null
        context.getSystemService(NotificationManager::class.java).cancel(NOTIFICATION_ID)
    }

    @Synchronized
    fun notification(context: Context): Notification {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                context.getString(R.string.status_channel),
                NotificationManager.IMPORTANCE_LOW,
            ),
        )
        val text = if (ProjectionService.running) R.string.projection_running else R.string.status_open
        val builder = Notification.Builder(context, CHANNEL_ID)
            .setContentTitle(texts?.title ?: context.getString(R.string.app_name))
            .setContentText(context.getString(text))
            .setSmallIcon(R.drawable.ic_notification)
            .setContentIntent(open(context, Intent.ACTION_MAIN, 0))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
        picture?.let { builder.setLargeIcon(it) }
        texts?.let {
            builder.addAction(Notification.Action.Builder(null, it.quit, open(context, ACTION_QUIT, 1)).build())
        }
        return builder.build()
    }

    /** Distinct [requestCode]s keep the two PendingIntents from replacing each other. */
    private fun open(context: Context, action: String, requestCode: Int): PendingIntent =
        PendingIntent.getActivity(
            context,
            requestCode,
            Intent(context, MainActivity::class.java)
                .setAction(action)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE,
        )
}

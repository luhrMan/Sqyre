package com.sqyre.app

import android.accessibilityservice.AccessibilityService
import android.graphics.Bitmap
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.drawable.BitmapDrawable
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager
import android.widget.ImageView
import android.widget.PopupMenu
import java.nio.ByteBuffer
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * One small [WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY] per macro button.
 *
 * Touches outside a button pass through (`FLAG_NOT_TOUCH_MODAL`). The windows do not take
 * focus, so the app underneath stays the foreground package. Must be added from the
 * accessibility service; that window type is trusted and can stay fully opaque.
 *
 * Long-press opens a PopupMenu (Open settings / Disable), matching desktop right-click.
 */
internal object OverlayWindows {
    private const val TAG = "SqyreOverlay"
    private const val TAP_SLOP = 24f
    private const val MENU_OPEN_SETTINGS = 1
    private const val MENU_DISABLE = 2

    /** `MotionEvent.FLAG_IS_ACCESSIBILITY_EVENT`, which the SDK hides. */
    private const val FROM_ACCESSIBILITY = 0x800

    /** How long the input system may take to hear that a window lets touches through. */
    private const val LET_THROUGH_MS = 50L

    /** How long a touch may reach its window after the gesture it cancelled. */
    private const val TOUCH_ARRIVES_MS = 150L
    private const val TOUCH_ENDS_MS = 30_000L

    /** What a touch on a window does: `OverlayTouch` in `crates/sqyre-android`, by its codes. */
    enum class Touch {
        IGNORE,
        PRESS,
        RELOCATE,
        RUN_CONTROL,
        ;

        companion object {
            fun of(code: Int): Touch = entries[code]
        }
    }

    /** How the user's last touch of a run control ended. */
    enum class ControlTouch { NONE, PRESSED, DRAGGED }

    private class Slot(val view: ImageView, var touch: Touch)

    private class Drag(
        val downX: Float,
        val downY: Float,
        val originX: Int,
        val originY: Int,
        var longPressFired: Boolean = false,
        var longPress: Runnable? = null,
        /** Past the slop, on a run control: the touch moves it and presses nothing. */
        var moving: Boolean = false,
    )

    private val slots = LinkedHashMap<String, Slot>()
    private val drags = HashMap<String, Drag>()
    private val main = Handler(Looper.getMainLooper())
    private var windowManager: WindowManager? = null

    /** Where a macro's stroke goes now, in screen pixels. Main thread only. */
    private var stroke: RectF? = null

    /** Guards the three below, which a run's thread waits on. */
    private val controlLock = Object()
    private var controlTouches = 0
    private var controlHeld = false
    private var controlTouch = ControlTouch.NONE
    private val longPressMs = ViewConfiguration.getLongPressTimeout().toLong()

    fun upsert(
        service: AccessibilityService,
        id: String,
        x: Int,
        y: Int,
        w: Int,
        h: Int,
        rgba: ByteArray,
        touch: Touch,
        label: String,
    ): Boolean {
        if (w <= 0 || h <= 0 || rgba.size < w * h * 4) return false
        return onMain {
            // The service went off since this was asked for.
            if (SqyreAccessibilityService.instance !== service) return@onMain
            val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            bitmap.copyPixelsFromBuffer(ByteBuffer.wrap(rgba, 0, w * h * 4))
            val wm = manager(service)
            val existing = slots[id]
            if (existing == null) {
                val view = ImageView(service).apply {
                    setImageBitmap(bitmap)
                    contentDescription = label
                    setOnTouchListener(listener(id))
                }
                wm.addView(view, layoutParams(x, y, w, h))
                slots[id] = Slot(view, touch)
                if (touch == Touch.RUN_CONTROL) keepFromBackGesture(view, w, h)
            } else {
                val previous = existing.view.drawable
                existing.view.setImageBitmap(bitmap)
                (previous as? BitmapDrawable)?.bitmap?.recycle()
                existing.view.contentDescription = label
                existing.touch = touch
                val lp = existing.view.layoutParams as WindowManager.LayoutParams
                lp.x = x
                lp.y = y
                lp.width = w
                lp.height = h
                wm.updateViewLayout(existing.view, lp)
                if (touch == Touch.RUN_CONTROL) keepFromBackGesture(existing.view, w, h)
            }
        }
    }

    /** At the screen's edge, Android would take a drag for its swipe back. */
    private fun keepFromBackGesture(view: View, w: Int, h: Int) {
        view.systemGestureExclusionRects = listOf(Rect(0, 0, w, h))
    }

    fun remove(id: String): Boolean = onMain {
        cancelLongPress(id)
        val slot = slots.remove(id) ?: return@onMain
        if (drags.remove(id) != null && slot.touch == Touch.RUN_CONTROL) controlLeft(ControlTouch.DRAGGED)
        removeView(slot)
    }

    /** Remove every window. The next one is the service's that is on then: an ended one's manager draws none. */
    fun clear() {
        onMain {
            for (id in slots.keys.toList()) cancelLongPress(id)
            val leaving = slots.values.toList()
            slots.clear()
            drags.clear()
            controlLeft(ControlTouch.DRAGGED)
            for (slot in leaving) removeView(slot)
            windowManager = null
        }
    }

    /**
     * Run [block], which has a macro touch the screen within [bounds], with the run controls there
     * letting touches through to the app below. Call it from a run's thread, never the main one.
     */
    fun underRunControls(bounds: RectF, block: () -> Int): Int {
        val open = FutureTask { letThrough(bounds) }
        main.post(open)
        try {
            if (open.get(TOUCH_ENDS_MS, TimeUnit.MILLISECONDS)) Thread.sleep(LET_THROUGH_MS)
            return block()
        } finally {
            main.post { takeTouches() }
        }
    }

    /** Whether any control is in the way of [bounds]. */
    private fun letThrough(bounds: RectF): Boolean {
        stroke = bounds
        val covered = slots.values.filter { it.touch == Touch.RUN_CONTROL && isUnder(it, bounds) }
        for (slot in covered) setTouchable(slot, false)
        return covered.isNotEmpty()
    }

    private fun takeTouches() {
        stroke = null
        for (slot in slots.values) {
            if (slot.touch == Touch.RUN_CONTROL) setTouchable(slot, true)
        }
    }

    private fun isUnder(slot: Slot, bounds: RectF): Boolean {
        val lp = slot.view.layoutParams as WindowManager.LayoutParams
        // By hand: a tap's bounds are empty, which intersects nothing.
        return bounds.right >= lp.x && bounds.left <= lp.x + lp.width &&
            bounds.bottom >= lp.y && bounds.top <= lp.y + lp.height
    }

    private fun setTouchable(slot: Slot, touchable: Boolean) {
        val lp = slot.view.layoutParams as WindowManager.LayoutParams
        val through = WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
        val flags = if (touchable) lp.flags and through.inv() else lp.flags or through
        if (flags == lp.flags) return
        lp.flags = flags
        try {
            windowManager?.updateViewLayout(slot.view, lp)
        } catch (e: IllegalArgumentException) {
            Log.w(TAG, "run control already detached", e)
        }
    }

    /** How many times the user has touched a run control. */
    fun controlTouches(): Int = synchronized(controlLock) { controlTouches }

    /**
     * Wait until the user holds no run control, and tell how a touch that was waited for ended.
     * Android would hand a stroke dispatched meanwhile to the control that is held.
     */
    fun awaitControlLeft(): ControlTouch = synchronized(controlLock) {
        if (!controlHeld) return ControlTouch.NONE
        awaitControl(TOUCH_ENDS_MS) { !controlHeld }
        controlTouch
    }

    /** Wait for the end of the user's touch of a run control that came after [before] others. */
    fun awaitControlTouch(before: Int): ControlTouch = synchronized(controlLock) {
        awaitControl(TOUCH_ARRIVES_MS) { controlTouches != before }
        if (controlTouches == before) return ControlTouch.NONE
        awaitControl(TOUCH_ENDS_MS) { !controlHeld }
        controlTouch
    }

    private fun awaitControl(atMostMs: Long, reached: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + atMostMs
        while (!reached()) {
            val left = deadline - SystemClock.uptimeMillis()
            if (left <= 0) return
            controlLock.wait(left)
        }
    }

    private fun controlTouched() = synchronized(controlLock) {
        controlTouches += 1
        controlHeld = true
        controlTouch = ControlTouch.NONE
    }

    private fun controlLeft(how: ControlTouch) = synchronized(controlLock) {
        controlHeld = false
        controlTouch = how
        controlLock.notifyAll()
    }

    private fun manager(service: AccessibilityService): WindowManager {
        val wm = windowManager ?: service.getSystemService(WindowManager::class.java)
        windowManager = wm
        return wm
    }

    private fun removeView(slot: Slot) {
        val wm = windowManager ?: return
        try {
            wm.removeView(slot.view)
        } catch (_: IllegalArgumentException) {
            // Already detached (service teardown).
        }
        (slot.view.drawable as? BitmapDrawable)?.bitmap?.recycle()
    }

    private fun layoutParams(x: Int, y: Int, w: Int, h: Int) = WindowManager.LayoutParams(
        w,
        h,
        WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
            WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        PixelFormat.TRANSLUCENT,
    ).apply {
        gravity = Gravity.TOP or Gravity.START
        this.x = x
        this.y = y
    }

    private fun cancelLongPress(id: String) {
        val drag = drags[id] ?: return
        drag.longPress?.let { main.removeCallbacks(it) }
        drag.longPress = null
    }

    private fun showContextMenu(id: String, view: View) {
        // Anchored PopupMenu stays on-screen and dismisses on outside tap
        // (cancel — same as desktop click-away / Cancel row).
        val popup = PopupMenu(view.context, view)
        popup.menu.add(0, MENU_OPEN_SETTINGS, 0, "Open settings")
        popup.menu.add(0, MENU_DISABLE, 1, "Disable")
        popup.setOnMenuItemClickListener { item ->
            when (item.itemId) {
                MENU_OPEN_SETTINGS ->
                    SqyreBridge.nativeOnOverlayContextAction(id, "open_settings")
                MENU_DISABLE ->
                    SqyreBridge.nativeOnOverlayContextAction(id, "disable")
            }
            true
        }
        try {
            popup.show()
        } catch (e: Exception) {
            Log.w(TAG, "overlay context menu failed", e)
        }
    }

    private fun listener(id: String) = View.OnTouchListener { view, event ->
        val slot = slots[id] ?: return@OnTouchListener false
        if (slot.touch == Touch.RUN_CONTROL) onRunControl(id, slot, event) else onButton(id, slot, view, event)
    }

    private fun isPastSlop(drag: Drag, event: MotionEvent): Boolean =
        abs(event.rawX - drag.downX) >= TAP_SLOP || abs(event.rawY - drag.downY) >= TAP_SLOP

    private fun moveWith(slot: Slot, drag: Drag, event: MotionEvent) {
        val lp = slot.view.layoutParams as WindowManager.LayoutParams
        lp.x = drag.originX + (event.rawX - drag.downX).roundToInt()
        lp.y = drag.originY + (event.rawY - drag.downY).roundToInt()
        windowManager?.updateViewLayout(slot.view, lp)
    }

    private fun onRunControl(id: String, slot: Slot, event: MotionEvent): Boolean {
        // The macro's own touch, which came before the window let it through.
        if (event.flags and FROM_ACCESSIBILITY != 0) return true
        val lp = slot.view.layoutParams as WindowManager.LayoutParams
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                // The same before Android 12, which does not mark them.
                if (stroke?.let { isUnder(slot, it) } == true) return true
                drags[id] = Drag(event.rawX, event.rawY, lp.x, lp.y)
                controlTouched()
            }
            MotionEvent.ACTION_MOVE -> {
                val drag = drags[id] ?: return true
                drag.moving = drag.moving || isPastSlop(drag, event)
                if (drag.moving) moveWith(slot, drag, event)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val drag = drags.remove(id) ?: return true
                when {
                    drag.moving -> {
                        SqyreBridge.nativeOnOverlayMoved(id, lp.x, lp.y)
                        controlLeft(ControlTouch.DRAGGED)
                    }
                    event.actionMasked == MotionEvent.ACTION_UP -> {
                        // First the stop, then the run's thread that waits for this touch.
                        SqyreBridge.nativeOnOverlayClick(id)
                        controlLeft(ControlTouch.PRESSED)
                    }
                    else -> controlLeft(ControlTouch.DRAGGED)
                }
            }
            else -> return false
        }
        return true
    }

    private fun onButton(id: String, slot: Slot, view: View, event: MotionEvent): Boolean {
        val lp = slot.view.layoutParams as WindowManager.LayoutParams
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                cancelLongPress(id)
                val drag = Drag(event.rawX, event.rawY, lp.x, lp.y)
                if (slot.touch == Touch.PRESS) {
                    val pending = Runnable {
                        val current = drags[id] ?: return@Runnable
                        current.longPressFired = true
                        current.longPress = null
                        showContextMenu(id, view)
                    }
                    drag.longPress = pending
                    main.postDelayed(pending, longPressMs)
                }
                drags[id] = drag
            }
            MotionEvent.ACTION_MOVE -> {
                val drag = drags[id] ?: return true
                if (isPastSlop(drag, event)) cancelLongPress(id)
                if (slot.touch == Touch.RELOCATE) moveWith(slot, drag, event)
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                val drag = drags.remove(id)
                drag?.longPress?.let { main.removeCallbacks(it) }
                if (slot.touch == Touch.RELOCATE) {
                    SqyreBridge.nativeOnOverlayMoved(id, lp.x, lp.y)
                } else if (
                    event.actionMasked == MotionEvent.ACTION_UP &&
                    slot.touch == Touch.PRESS &&
                    drag != null &&
                    !drag.longPressFired &&
                    !isPastSlop(drag, event)
                ) {
                    SqyreBridge.nativeOnOverlayClick(id)
                }
            }
            else -> return false
        }
        return true
    }

    /**
     * Run [block] on the main thread without waiting.
     *
     * The overlay host calls this from its own thread and must not block: a waiting host
     * joined from the main thread would deadlock the looper that runs [block]. Posts stay
     * ordered, so a remove cannot pass the upsert that came before it.
     */
    private fun onMain(block: () -> Unit): Boolean {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return runBlock(block)
        }
        main.post { runBlock(block) }
        return true
    }

    private fun runBlock(block: () -> Unit): Boolean = try {
        block()
        true
    } catch (e: Exception) {
        Log.w(TAG, "overlay window update failed", e)
        false
    }
}

package sh.mdt.device

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import java.io.File
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.Lifecycle
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class WatchArgs { lateinit var channel: Channel }

@InvokeArg
class ExportArgs { lateinit var path: String }
@InvokeArg
class NameArgs { lateinit var uri: String }

@TauriPlugin
class DevicePlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun fileName(invoke: Invoke) {
        val args = invoke.parseArgs(NameArgs::class.java)
        activity.contentResolver.query(Uri.parse(args.uri), arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) { invoke.resolveObject(cursor.getString(0)); return }
        }
        invoke.reject("The document provider did not supply a filename")
    }
    @Command
    fun exportFile(invoke: Invoke) {
        val args = invoke.parseArgs(ExportArgs::class.java)
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "application/octet-stream"
            putExtra(Intent.EXTRA_TITLE, File(args.path).name)
        }
        startActivityForResult(invoke, intent, "exportResult")
    }
    @ActivityCallback
    fun exportResult(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null) { invoke.resolveObject(false); return }
        val path = invoke.parseArgs(ExportArgs::class.java).path
        Thread {
            try {
                activity.contentResolver.openOutputStream(uri, "wt")?.use { output ->
                    File(path).inputStream().use { it.copyTo(output) }
                } ?: throw IllegalStateException("Cannot write to this document")
                invoke.resolveObject(true)
            } catch (error: Exception) { invoke.reject(error.message ?: "Export failed") }
        }.start()
    }
    private val main = Handler(Looper.getMainLooper())
    private val connectivity = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    private val power = activity.getSystemService(Context.POWER_SERVICE) as PowerManager
    private var channel: Channel? = null
    private var caps: NetworkCapabilities? = null
    private var plugged: Boolean? = null
    private var foreground = false
    private var started = false
    private val heartbeat = object : Runnable {
        override fun run() { report(); if (foreground) main.postDelayed(this, 20_000) }
    }
    private val network = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, next: NetworkCapabilities) {
            main.post { caps = next; report() }
        }
        override fun onLost(network: Network) { main.post { caps = null; report() } }
    }
    private val battery = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_BATTERY_CHANGED) {
                val source = intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, -1)
                plugged = if (source < 0) null else source != 0
            }
            report()
        }
    }
    @Command
    fun watch(invoke: Invoke) {
        channel = invoke.parseArgs(WatchArgs::class.java).channel
        foreground = (activity as AppCompatActivity).lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)
        if (!started) {
            started = true
            connectivity.registerDefaultNetworkCallback(network)
            val filter = IntentFilter(Intent.ACTION_BATTERY_CHANGED).apply { addAction(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED) }
            if (Build.VERSION.SDK_INT >= 33) activity.registerReceiver(battery, filter, Context.RECEIVER_NOT_EXPORTED)
            else @Suppress("DEPRECATION") activity.registerReceiver(battery, filter)
        }
        main.removeCallbacks(heartbeat)
        main.post(heartbeat)
        invoke.resolve()
    }
    private fun report() {
        val current = caps
        val connection = when {
            current == null -> "unknown"
            !current.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) -> "offline"
            current.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) -> "cellular"
            current.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> "wifi"
            else -> "other"
        }
        channel?.send(JSObject().apply {
            put("power", when (plugged) { true -> "external"; false -> "battery"; null -> "unknown" })
            put("connection", connection)
            put("expensive", current?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) != true)
            put("constrained", connectivity.restrictBackgroundStatus == ConnectivityManager.RESTRICT_BACKGROUND_STATUS_ENABLED)
            put("low_power", power.isPowerSaveMode)
            put("foreground", foreground)
        })
    }
    override fun onPause(activity: AppCompatActivity) {
        foreground = false
        main.removeCallbacks(heartbeat)
        report()
    }
    override fun onResume(activity: AppCompatActivity) {
        foreground = true
        main.removeCallbacks(heartbeat)
        main.post(heartbeat)
    }
    override fun onDestroy(activity: AppCompatActivity) {
        foreground = false
        report()
        main.removeCallbacksAndMessages(null)
        if (started) {
            connectivity.unregisterNetworkCallback(network)
            activity.unregisterReceiver(battery)
        }
        channel = null
    }
}

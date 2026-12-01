package com.mvfile.app.data

import android.content.Context
import android.os.Build
import com.mvfile.app.core.copySharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

enum class ThemeMode(val label: String) {
    SYSTEM("System"),
    LIGHT("Light"),
    DARK("Dark"),
}

data class AppSettings(
    val deviceName: String,
    val listenPort: Int,
    val theme: ThemeMode,
    val receiverEnabled: Boolean,
    val organizerTreeUri: String?,
    /** SAF folder incoming files are placed in; null means Downloads/mvFile. */
    val receiveTreeUri: String?,
)

private const val PREFS_NAME = "mvfile_settings"
private const val LEGACY_PREFS_NAME = "filedrop_settings"

/**
 * Open the mvFile settings, copying an existing pre-rename settings file once so
 * upgrades keep the device name, port, theme and selected folders.
 */
private fun openPreferences(context: Context): android.content.SharedPreferences {
    val current = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    if (current.all.isNotEmpty()) return current
    val legacy = context.getSharedPreferences(LEGACY_PREFS_NAME, Context.MODE_PRIVATE)
    if (legacy.all.isNotEmpty()) {
        copySharedPreferences(legacy, current)
    }
    return current
}

class SettingsStore(context: Context) {
    private val prefs = openPreferences(context)

    private val _settings = MutableStateFlow(load())
    val settings: StateFlow<AppSettings> = _settings

    private fun load(): AppSettings {
        val fallbackName = "${Build.MODEL} (mvFile)".take(64)
        return AppSettings(
            deviceName = prefs.getString("device_name", fallbackName)?.take(64) ?: fallbackName,
            listenPort = prefs.getInt("listen_port", 45998).coerceIn(1024, 65535),
            theme = runCatching {
                ThemeMode.valueOf(prefs.getString("theme", ThemeMode.SYSTEM.name)!!)
            }.getOrDefault(ThemeMode.SYSTEM),
            receiverEnabled = prefs.getBoolean("receiver_enabled", true),
            organizerTreeUri = prefs.getString("organizer_tree_uri", null),
            receiveTreeUri = prefs.getString("receive_tree_uri", null),
        )
    }

    fun updateDeviceName(value: String) {
        val cleaned = value.filterNot { it.isISOControl() }.trim().take(64)
        if (cleaned.isEmpty()) return
        prefs.edit().putString("device_name", cleaned).apply()
        _settings.value = _settings.value.copy(deviceName = cleaned)
    }

    fun updatePort(value: Int) {
        val port = value.coerceIn(1024, 65535)
        prefs.edit().putInt("listen_port", port).apply()
        _settings.value = _settings.value.copy(listenPort = port)
    }

    fun updateTheme(mode: ThemeMode) {
        prefs.edit().putString("theme", mode.name).apply()
        _settings.value = _settings.value.copy(theme = mode)
    }

    fun setReceiverEnabled(enabled: Boolean) {
        prefs.edit().putBoolean("receiver_enabled", enabled).apply()
        _settings.value = _settings.value.copy(receiverEnabled = enabled)
    }

    fun setOrganizerTreeUri(uri: String?) {
        prefs.edit().putString("organizer_tree_uri", uri).apply()
        _settings.value = _settings.value.copy(organizerTreeUri = uri)
    }

    fun setReceiveTreeUri(uri: String?) {
        prefs.edit().putString("receive_tree_uri", uri).apply()
        _settings.value = _settings.value.copy(receiveTreeUri = uri)
    }
}

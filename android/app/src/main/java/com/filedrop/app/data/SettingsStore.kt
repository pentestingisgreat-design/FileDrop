package com.filedrop.app.data

import android.content.Context
import android.os.Build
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
    /** SAF folder incoming files are placed in; null means Downloads/FileDrop. */
    val receiveTreeUri: String?,
)

class SettingsStore(context: Context) {
    private val prefs = context.getSharedPreferences("filedrop_settings", Context.MODE_PRIVATE)

    private val _settings = MutableStateFlow(load())
    val settings: StateFlow<AppSettings> = _settings

    private fun load(): AppSettings {
        val fallbackName = "${Build.MODEL} (FileDrop)".take(64)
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

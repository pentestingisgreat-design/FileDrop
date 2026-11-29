package com.filedrop.app

import android.app.Application
import com.filedrop.app.core.DeviceIdentity
import com.filedrop.app.data.HistoryStore
import com.filedrop.app.data.SettingsStore
import com.filedrop.app.data.TransferRepository

class AppGraph(application: Application) {
    val settings = SettingsStore(application)
    val history = HistoryStore(application)
    val identity: DeviceIdentity by lazy { DeviceIdentity(application) }
    val repository: TransferRepository by lazy {
        TransferRepository(application, identity, settings, history)
    }
}

class FileDropApplication : Application() {
    lateinit var graph: AppGraph
        private set

    override fun onCreate() {
        super.onCreate()
        graph = AppGraph(this)
    }
}

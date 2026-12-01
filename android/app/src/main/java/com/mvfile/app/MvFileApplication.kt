package com.mvfile.app

import android.app.Application
import com.mvfile.app.core.DeviceIdentity
import com.mvfile.app.data.HistoryStore
import com.mvfile.app.data.SettingsStore
import com.mvfile.app.data.TransferRepository

class AppGraph(application: Application) {
    val settings = SettingsStore(application)
    val history = HistoryStore(application)
    val identity: DeviceIdentity by lazy { DeviceIdentity(application) }
    val repository: TransferRepository by lazy {
        TransferRepository(application, identity, settings, history)
    }
}

class MvFileApplication : Application() {
    lateinit var graph: AppGraph
        private set

    override fun onCreate() {
        super.onCreate()
        graph = AppGraph(this)
    }
}

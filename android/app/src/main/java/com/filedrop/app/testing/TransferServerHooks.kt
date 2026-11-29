package com.filedrop.app.testing

/** Instrumentation-test hook for discovering the live receiver port. */
object TransferServerHooks {
    @Volatile var lastStartedPort: Int? = null
    @Volatile var onStarted: ((Int) -> Unit)? = null

    fun onStarted(port: Int) {
        lastStartedPort = port
        onStarted?.invoke(port)
    }
}

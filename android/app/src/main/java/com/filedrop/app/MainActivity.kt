package com.filedrop.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.filedrop.app.service.TransferService
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.FileDropTheme
import com.filedrop.app.ui.screens.HomeScreen
import com.filedrop.app.ui.screens.OrganizerScreen
import com.filedrop.app.ui.screens.ReceiveScreen
import com.filedrop.app.ui.screens.SendScreen
import com.filedrop.app.ui.screens.SettingsScreen
import com.filedrop.app.ui.screens.TransfersScreen

class MainActivity : ComponentActivity() {
    private val notificationPermission = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
        val graph = (application as FileDropApplication).graph
        if (graph.settings.settings.value.receiverEnabled) {
            runCatching { TransferService.start(this) }
        }
        setContent {
            val vm: AppViewModel = viewModel()
            val settings by vm.settings.collectAsStateWithLifecycle()
            FileDropTheme(settings.theme) {
                FileDropApp(vm)
            }
        }
    }
}

private data class Tab(val route: String, val label: String, val icon: ImageVector)

private val tabs = listOf(
    Tab("home", "Home", Icons.Rounded.Home),
    Tab("send", "Send", Icons.Rounded.Send),
    Tab("receive", "Receive", Icons.Rounded.Download),
    Tab("transfers", "Transfers", Icons.Rounded.History),
    Tab("settings", "Settings", Icons.Rounded.Settings),
)

@Composable
private fun FileDropApp(vm: AppViewModel) {
    var tab by rememberSaveable { mutableStateOf("home") }
    var organizerOpen by rememberSaveable { mutableStateOf(false) }
    val snackbar = remember { SnackbarHostState() }
    val context = LocalContext.current
    LaunchedEffect(Unit) {
        vm.repository.messages.collect { message ->
            snackbar.showSnackbar(message)
        }
    }
    BackHandler(enabled = organizerOpen) { organizerOpen = false }

    Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Scaffold(
            containerColor = MaterialTheme.colorScheme.background,
            snackbarHost = { SnackbarHost(snackbar) },
            bottomBar = {
                if (!organizerOpen) {
                    NavigationBar(containerColor = MaterialTheme.colorScheme.surfaceContainer) {
                        tabs.forEach { item ->
                            NavigationBarItem(
                                selected = tab == item.route,
                                onClick = { tab = item.route },
                                icon = { Icon(item.icon, contentDescription = item.label) },
                                label = { Text(item.label) },
                            )
                        }
                    }
                }
            },
        ) { padding ->
            Box(modifier = Modifier.fillMaxSize().padding(padding)) {
                if (organizerOpen) {
                    OrganizerScreen(vm, onBack = { organizerOpen = false })
                } else {
                    when (tab) {
                        "home" -> HomeScreen(
                            vm = vm,
                            onSend = { tab = "send" },
                            onReceive = { tab = "receive" },
                            onTransfers = { tab = "transfers" },
                            onOrganizer = { organizerOpen = true },
                        )
                        "send" -> SendScreen(vm)
                        "receive" -> ReceiveScreen(vm)
                        "transfers" -> TransfersScreen(vm)
                        "settings" -> SettingsScreen(vm, onOrganizer = { organizerOpen = true })
                    }
                }
            }
        }
    }
}

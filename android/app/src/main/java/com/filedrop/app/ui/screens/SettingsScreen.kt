package com.filedrop.app.ui.screens

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import android.os.Build
import androidx.compose.runtime.produceState
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.BuildConfig
import com.filedrop.app.data.ThemeMode
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.InfoCard
import com.filedrop.app.ui.ScreenHeader
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.TopSpacing

@Composable
fun SettingsScreen(vm: AppViewModel, onOrganizer: () -> Unit) {
    val settings by vm.settings.collectAsStateWithLifecycle()
    val status by vm.repository.serverStatus.collectAsStateWithLifecycle()
    val context = LocalContext.current
    var deviceName by remember(settings.deviceName) { mutableStateOf(settings.deviceName) }
    var port by remember(settings.listenPort) { mutableStateOf(settings.listenPort.toString()) }
    val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { vm.organizer.chooseTree(it, context) }
    }
    val organizer by vm.organizer.state.collectAsStateWithLifecycle()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = TopSpacing, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item { ScreenHeader("Settings", "Device identity, receiver, and appearance.") }
        item { SectionLabel("This device") }
        item {
            InfoCard {
                Column {
                    OutlinedTextField(
                        value = deviceName,
                        onValueChange = { deviceName = it.take(64) },
                        label = { Text("Device name") },
                        modifier = Modifier.fillMaxWidth(),
                        singleLine = true,
                    )
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedTextField(
                            value = port,
                            onValueChange = { port = it.filter(Char::isDigit).take(5) },
                            label = { Text("Port") },
                            modifier = Modifier.weight(1f),
                            singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        )
                        Button(
                            onClick = {
                                vm.setDeviceName(deviceName)
                                port.toIntOrNull()?.let(vm::setPort)
                            },
                            modifier = Modifier.align(Alignment.CenterVertically),
                        ) { Text("Apply") }
                    }
                    Text(
                        "Changing the port restarts the receiver. Current state: ${status.message}",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        item {
            InfoCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Receive in background", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Keeps discovery and incoming transfers available while the app is not open. Android shows an ongoing notification.",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(
                        checked = settings.receiverEnabled,
                        onCheckedChange = vm::setReceiverEnabled,
                    )
                }
            }
        }
        item { SectionLabel("Receive folder") }
        item {
            val receiveLabel by produceState(initialValue = "", key1 = settings.receiveTreeUri) {
                value = vm.receiveFolderLabel()
            }
            val receivePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
                uri?.let(vm::setReceiveTreeUri)
            }
            InfoCard {
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Download, contentDescription = null)
                        Spacer(Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                receiveLabel.ifEmpty {
                                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                                        "Downloads/FileDrop"
                                    } else {
                                        "App storage/FileDrop"
                                    }
                                },
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                if (settings.receiveTreeUri == null) {
                                    "Default location, visible in Files under Downloads/FileDrop. Choose a folder to receive somewhere else."
                                } else {
                                    "Incoming files are written straight into this folder, subfolders included."
                                },
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 2,
                            )
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedButton(
                            onClick = { receivePicker.launch(null) },
                            modifier = Modifier.weight(1f),
                        ) { Text("Choose folder") }
                        TextButton(
                            onClick = { vm.setReceiveTreeUri(null) },
                            enabled = settings.receiveTreeUri != null,
                        ) { Text("Use default") }
                    }
                }
            }
        }
        item { SectionLabel("Appearance") }
        item {
            InfoCard {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(Icons.Rounded.Tune, contentDescription = null)
                    Spacer(Modifier.width(10.dp))
                    Text("Theme", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        ThemeMode.entries.forEach { mode ->
                            FilterChip(
                                selected = settings.theme == mode,
                                onClick = { vm.setTheme(mode) },
                                label = { Text(mode.label) },
                            )
                        }
                    }
                }
            }
        }
        item { SectionLabel("Downloads organizer") }
        item {
            InfoCard {
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Folder, contentDescription = null)
                        Spacer(Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                organizer.treeName ?: "No folder selected",
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                organizer.treeUri ?: "Grant access to a folder to scan and sort it.",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                            )
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedButton(
                            onClick = { folderPicker.launch(null) },
                            modifier = Modifier.weight(1f),
                        ) { Text("Choose folder") }
                        Button(
                            onClick = onOrganizer,
                            modifier = Modifier.weight(1f),
                            enabled = organizer.treeUri != null,
                        ) { Text("Open organizer") }
                    }
                }
            }
        }
        item { SectionLabel("Security & privacy") }
        item {
            InfoCard {
                Row(verticalAlignment = Alignment.Top) {
                    Icon(Icons.Rounded.Lock, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                    Spacer(Modifier.width(10.dp))
                    Column {
                        Text("No cloud, no account", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Transfers go directly between devices over your local network using TLS 1.2/1.3. The receiver certificate is pinned by SHA-256; every file is verified before it is placed. Android blocks cleartext HTTP.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
        item { HorizontalDivider() }
        item { SectionLabel("About") }
        item {
            InfoCard {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("FileDrop ${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Protocol v1.0 · minimum Android 8.0 (API 26) · target API 35",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        "Compatible with FileDrop for Linux 1.0. Permissions: local network, camera (QR pairing), notifications (transfer status), and user-selected storage via the Storage Access Framework.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        "Open source · no telemetry",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
        }
    }
}

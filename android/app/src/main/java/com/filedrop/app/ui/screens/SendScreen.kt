package com.filedrop.app.ui.screens

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material.icons.rounded.WifiTethering
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.core.PeerDevice
import com.filedrop.app.core.formatBytes
import com.filedrop.app.data.OutgoingPhase
import com.filedrop.app.data.OutgoingTransfer
import com.filedrop.app.data.SelectedFile
import com.filedrop.app.net.ProbeResult
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.EmptyPanel
import com.filedrop.app.ui.FileRow
import com.filedrop.app.ui.InfoCard
import com.filedrop.app.ui.PanelShape
import com.filedrop.app.ui.ScreenHeader
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.StatusPill
import com.filedrop.app.ui.TopSpacing
import com.filedrop.app.ui.TransferProgress
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.launch

@Composable
fun SendScreen(vm: AppViewModel) {
    val devices by vm.repository.devices.collectAsStateWithLifecycle()
    val paired by vm.repository.paired.collectAsStateWithLifecycle()
    val selected by vm.selectedFiles.collectAsStateWithLifecycle()
    val selecting by vm.selecting.collectAsStateWithLifecycle()
    val outgoing by vm.repository.outgoing.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()

    var pairTarget by remember { mutableStateOf<PeerDevice?>(null) }
    var suggestedCode by remember { mutableStateOf("") }
    var manualOpen by remember { mutableStateOf(false) }

    val pickFiles = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris -> vm.addDocuments(uris) }
    val pickFolder = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree(),
    ) { uri -> uri?.let(vm::addFolder) }
    val scan = rememberLauncherForActivityResult(ScanContract()) { result ->
        val contents = result.contents
        if (contents != null) {
            vm.repository.parsePairingPayload(contents).fold(
                onSuccess = {
                    suggestedCode = it.code
                    pairTarget = it.peer
                },
                onFailure = { vm.repository.postMessage(it.message ?: "Invalid QR code") },
            )
        }
    }

    val active = outgoing.filter { !it.phase.terminal }
    val total = selected.sumOf { it.size }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = TopSpacing, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            ScreenHeader(
                "Send",
                "Pair once, then send files or whole folders.",
                trailing = {
                    IconButton(onClick = vm::refresh) {
                        Icon(Icons.Rounded.Refresh, contentDescription = "Refresh nearby devices")
                    }
                },
            )
        }

        if (active.isNotEmpty()) {
            item { SectionLabel("Active transfer") }
            items(active, key = { it.id }) { transfer ->
                OutgoingCard(transfer) { vm.repository.cancelOutgoing(transfer.id) }
            }
        }

        item {
            if (paired != null) {
                PairedCard(
                    name = paired!!.device.name,
                    address = paired!!.device.address,
                    fingerprint = paired!!.device.fingerprint,
                    onUnpair = { vm.repository.unpair() },
                )
            } else {
                SectionLabel("Nearby devices")
            }
        }

        if (paired == null) {
            if (devices.isEmpty()) {
                item {
                    EmptyPanel(
                        icon = Icons.Rounded.Devices,
                        title = "No devices found yet",
                        body = "Open FileDrop on the other device. Both devices must be on the same Wi-Fi. You can also scan a QR code or enter an address.",
                    )
                }
            } else {
                items(devices, key = { it.id }) { device ->
                    val isPaired = paired?.device?.id == device.id
                    DeviceRow(device, isPaired) {
                        suggestedCode = ""
                        pairTarget = device
                    }
                }
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedButton(
                        onClick = { manualOpen = true },
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.WifiTethering, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text("Enter address")
                    }
                    Button(
                        onClick = {
                            scan.launch(
                                ScanOptions()
                                    .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                                    .setPrompt("Scan the FileDrop QR code")
                                    .setBeepEnabled(false)
                                    .setOrientationLocked(false),
                            )
                        },
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Rounded.QrCodeScanner, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text("Scan QR")
                    }
                }
            }
        }

        item {
            SectionLabel("Files to send")
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                FilledTonalButton(
                    onClick = { pickFiles.launch(arrayOf("*/*")) },
                    modifier = Modifier.weight(1f),
                    enabled = !selecting,
                ) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Add files")
                }
                FilledTonalButton(
                    onClick = { pickFolder.launch(null) },
                    modifier = Modifier.weight(1f),
                    enabled = !selecting,
                ) {
                    Icon(Icons.Rounded.Folder, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Add folder")
                }
            }
        }
        if (selecting) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                    Spacer(Modifier.width(10.dp))
                    Text("Reading selection…", style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        if (selected.isEmpty() && !selecting) {
            item {
                Text(
                    "Nothing selected. Files keep their names and folder structure.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            items(selected.size, key = { selected[it].uri.toString() + it }) { index ->
                val file = selected[index]
                FileRow(
                    name = file.relativePath,
                    detail = formatBytes(file.size),
                    icon = Icons.Rounded.Description,
                )
                SelectedRemoveButton(index, vm::removeSelected)
            }
            item {
                InfoCard {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                "${selected.size} file${if (selected.size == 1) "" else "s"}",
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                formatBytes(total),
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        TextButton(onClick = vm::clearSelected) { Text("Clear") }
                    }
                }
            }
        }
        item {
            Button(
                onClick = { vm.sendSelected() },
                enabled = paired != null && selected.isNotEmpty() && active.isEmpty() && !selecting,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(52.dp),
                shape = RoundedCornerShape(16.dp),
            ) {
                Icon(Icons.Rounded.Send, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(if (paired == null) "Pair a device first" else "Send to ${paired?.device?.name}")
            }
        }
        item {
            Text(
                "The receiver must approve before any file is accepted. Transfers are encrypted and verified with SHA-256.",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    pairTarget?.let { target ->
        PairDialog(
            vm = vm,
            peer = target,
            initialCode = suggestedCode,
            onDismiss = { pairTarget = null },
            onPaired = { pairTarget = null },
        )
    }
    if (manualOpen) {
        ManualConnectDialog(
            vm = vm,
            onDismiss = { manualOpen = false },
            onPaired = { manualOpen = false },
        )
    }
}

@Composable
private fun SelectedRemoveButton(index: Int, onRemove: (Int) -> Unit) {
    Box(
        modifier = Modifier.fillMaxWidth(),
        contentAlignment = Alignment.CenterEnd,
    ) {
        TextButton(onClick = { onRemove(index) }) {
            Icon(Icons.Rounded.Delete, contentDescription = null, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(4.dp))
            Text("Remove")
        }
    }
}

@Composable
private fun PairedCard(name: String, address: String, fingerprint: String, onUnpair: () -> Unit) {
    InfoCard {
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .background(MaterialTheme.colorScheme.primary.copy(alpha = 0.15f), CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Rounded.Check, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(name, style = MaterialTheme.typography.titleMedium)
                    Text(
                        "$address · pinned certificate",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                StatusPill("Paired")
            }
            Spacer(Modifier.height(10.dp))
            Text(
                fingerprint.take(16) + "…" + fingerprint.takeLast(8),
                style = MaterialTheme.typography.labelSmall,
                fontFamily = FontFamily.Monospace,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            TextButton(onClick = onUnpair, modifier = Modifier.align(Alignment.End)) {
                Text("Forget device")
            }
        }
    }
}

@Composable
private fun DeviceRow(device: PeerDevice, paired: Boolean, onClick: () -> Unit) {
    InfoCard(modifier = Modifier.clickable(onClick = onClick)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.Devices, contentDescription = null)
            }
            Spacer(Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(device.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    "${device.address}:${device.port} · v${device.version}",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (paired) StatusPill("Paired") else StatusPill(device.source.name.lowercase(), MaterialTheme.colorScheme.secondary)
        }
    }
}

@Composable
private fun PairDialog(
    vm: AppViewModel,
    peer: PeerDevice,
    initialCode: String,
    onDismiss: () -> Unit,
    onPaired: () -> Unit,
) {
    var code by remember(peer.id) { mutableStateOf(initialCode) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        title = { Text("Pair with ${peer.name}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    "Enter the 6-character code shown on the other device.",
                    style = MaterialTheme.typography.bodyMedium,
                )
                Text(
                    "Certificate ${peer.fingerprint.take(12)}…",
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                OutlinedTextField(
                    value = code,
                    onValueChange = {
                        code = it.uppercase().filter { ch -> ch.isLetterOrDigit() }.take(6)
                        error = null
                    },
                    label = { Text("Pairing code") },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.Characters,
                        keyboardType = KeyboardType.Text,
                    ),
                    isError = error != null,
                    enabled = !busy,
                )
                error?.let {
                    Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                }
            }
        },
        confirmButton = {
            Button(
                enabled = code.length == 6 && !busy,
                onClick = {
                    busy = true
                    error = null
                    scope.launch {
                        vm.pair(peer, code).fold(
                            onSuccess = { onPaired() },
                            onFailure = { error = it.message ?: "Pairing failed" },
                        )
                        busy = false
                    }
                },
            ) {
                if (busy) CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                else Text("Pair")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss, enabled = !busy) { Text("Cancel") }
        },
    )
}

@Composable
private fun ManualConnectDialog(
    vm: AppViewModel,
    onDismiss: () -> Unit,
    onPaired: () -> Unit,
) {
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("45998") }
    var code by remember { mutableStateOf("") }
    var probing by remember { mutableStateOf(false) }
    var pairing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var probe by remember { mutableStateOf<ProbeResult?>(null) }
    val scope = rememberCoroutineScope()

    AlertDialog(
        onDismissRequest = { if (!probing && !pairing) onDismiss() },
        title = { Text(if (probe == null) "Connect by address" else "Verify ${probe!!.name}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (probe == null) {
                    OutlinedTextField(
                        value = host,
                        onValueChange = { host = it; error = null },
                        label = { Text("IP address") },
                        placeholder = { Text("192.168.1.20") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    )
                    OutlinedTextField(
                        value = port,
                        onValueChange = { port = it.filter(Char::isDigit).take(5); error = null },
                        label = { Text("Port") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    )
                    Text(
                        "FileDrop only connects to addresses on your local network.",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    Text("Compare this certificate fingerprint with the one shown on the receiving device. If it does not match, cancel.", style = MaterialTheme.typography.bodyMedium)
                    Text(
                        probe!!.fingerprint.chunked(8).joinToString(" "),
                        style = MaterialTheme.typography.labelSmall,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    OutlinedTextField(
                        value = code,
                        onValueChange = {
                            code = it.uppercase().filter { ch -> ch.isLetterOrDigit() }.take(6)
                            error = null
                        },
                        label = { Text("Pairing code") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters),
                    )
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
            }
        },
        confirmButton = {
            if (probe == null) {
                Button(
                    enabled = host.isNotBlank() && !probing,
                    onClick = {
                        val parsedPort = port.toIntOrNull()
                        if (parsedPort == null) {
                            error = "Enter a valid port"
                            return@Button
                        }
                        probing = true
                        scope.launch {
                            vm.probe(host.trim(), parsedPort).fold(
                                onSuccess = { probe = it },
                                onFailure = { error = it.message ?: "Could not reach device" },
                            )
                            probing = false
                        }
                    },
                ) {
                    if (probing) CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                    else Text("Find device")
                }
            } else {
                Button(
                    enabled = code.length == 6 && !pairing,
                    onClick = {
                        val result = probe ?: return@Button
                        pairing = true
                        scope.launch {
                            val peer = PeerDevice(
                                id = result.id,
                                name = result.name,
                                address = result.host,
                                port = result.port,
                                fingerprint = result.fingerprint,
                                version = result.version,
                                source = com.filedrop.app.core.PeerSource.MANUAL,
                            )
                            vm.pair(peer, code).fold(
                                onSuccess = { onPaired() },
                                onFailure = { error = it.message ?: "Pairing failed" },
                            )
                            pairing = false
                        }
                    },
                ) {
                    if (pairing) CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                    else Text("Trust & pair")
                }
            }
        },
        dismissButton = {
            TextButton(
                onClick = onDismiss,
                enabled = !probing && !pairing,
            ) { Text("Cancel") }
        },
    )
}

@Composable
fun OutgoingCard(transfer: OutgoingTransfer, onCancel: () -> Unit) {
    InfoCard {
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(transfer.peerName, style = MaterialTheme.typography.titleMedium)
                    Text(
                        when (transfer.phase) {
                            OutgoingPhase.PREPARING -> "Hashing files for verification"
                            OutgoingPhase.AWAITING_APPROVAL -> "Waiting for receiver approval"
                            OutgoingPhase.TRANSFERRING -> transfer.currentFile ?: "Sending"
                            else -> transfer.phase.display
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                StatusPill(
                    transfer.phase.display,
                    if (transfer.phase == OutgoingPhase.FAILED) MaterialTheme.colorScheme.error
                    else MaterialTheme.colorScheme.primary,
                )
            }
            Spacer(Modifier.height(12.dp))
            TransferProgress(
                bytes = transfer.bytes,
                total = transfer.totalBytes,
                speed = transfer.speedBps.takeIf { transfer.phase == OutgoingPhase.TRANSFERRING },
                etaSeconds = transfer.etaSeconds,
            )
            Spacer(Modifier.height(8.dp))
            Text(
                "File ${transfer.filesDone.coerceAtMost(transfer.filesTotal)} of ${transfer.filesTotal}",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            transfer.error?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            }
            if (!transfer.phase.terminal) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    TextButton(onClick = onCancel) {
                        Icon(Icons.Rounded.Close, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Text("Cancel")
                    }
                }
            }
        }
    }
}

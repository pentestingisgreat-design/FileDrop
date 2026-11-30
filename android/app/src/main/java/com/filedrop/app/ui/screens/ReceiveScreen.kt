package com.filedrop.app.ui.screens

import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.QrCode2
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.core.SessionState
import com.filedrop.app.core.formatBytes
import com.filedrop.app.transfer.IncomingSessionUi
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.EmptyPanel
import com.filedrop.app.ui.InfoCard
import com.filedrop.app.ui.PanelShape
import com.filedrop.app.ui.ScreenHeader
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.StatusDot
import com.filedrop.app.ui.StatusPill
import com.filedrop.app.ui.TopSpacing
import com.filedrop.app.ui.TransferProgress
import com.filedrop.app.ui.generateQr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun ReceiveScreen(vm: AppViewModel) {
    val status by vm.repository.serverStatus.collectAsStateWithLifecycle()
    val pairing by vm.repository.pairingInfo.collectAsStateWithLifecycle()
    val incoming by vm.repository.incoming.collectAsStateWithLifecycle()
    val settings by vm.settings.collectAsStateWithLifecycle()
    val clipboard = LocalClipboardManager.current

    val pairingUri = vm.repository.pairingUri()
    val qr by produceState<ImageBitmap?>(initialValue = null, pairingUri) {
        value = withContext(Dispatchers.Default) {
            pairingUri?.let { runCatching { generateQr(it, 720) }.getOrNull() }
        }
    }
    val pending = incoming.filter { it.status == SessionState.PENDING }
    val active = incoming.filter { it.status == SessionState.APPROVED || it.status == SessionState.TRANSFERRING }
    val finished = incoming.filter { it.status.terminal }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = TopSpacing, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item { ScreenHeader("Receive", "Let another device send to this phone.") }
        item {
            InfoCard {
                Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        StatusDot(status.running)
                        Spacer(Modifier.width(8.dp))
                        Text(
                            if (status.running) "Ready to receive" else "Receiver is not running",
                            style = MaterialTheme.typography.labelLarge,
                        )
                        Spacer(Modifier.weight(1f))
                        Column(horizontalAlignment = Alignment.End) {
                            Text(
                                "LAN ${vm.repository.localAddress() ?: "-"}:${status.port}",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            vm.repository.tailnetAddress()?.let { address ->
                                Text(
                                    "Tailscale $address:${status.port}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                        }
                    }
                    Spacer(Modifier.height(18.dp))
                    if (status.running && qr != null) {
                        Box(
                            modifier = Modifier
                                .size(232.dp)
                                .background(Color.White, RoundedCornerShape(18.dp))
                                .padding(12.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Image(bitmap = qr!!, contentDescription = "FileDrop pairing QR code")
                        }
                        Spacer(Modifier.height(16.dp))
                    } else if (!status.running) {
                        EmptyPanel(
                            icon = Icons.Rounded.QrCode2,
                            title = "Receiver offline",
                            body = status.message,
                        )
                    }
                    Text(
                        "PAIRING CODE",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        pairing.code.toCharArray().joinToString(" "),
                        style = MaterialTheme.typography.displaySmall,
                        fontFamily = FontFamily.Monospace,
                        color = MaterialTheme.colorScheme.primary,
                    )
                    Text(
                        "Expires in ${pairing.remainingSeconds}s · device ${settings.deviceName}",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.height(12.dp))
                    OutlinedButton(onClick = vm.repository::rotatePairingCode) {
                        Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text("New code")
                    }
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "Scan this code in FileDrop on the sending device, or enter the address and code under “Enter address”.",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    )
                }
            }
        }
        if (pending.isNotEmpty()) {
            item { SectionLabel("Waiting for your approval") }
            items(pending, key = { it.id }) { session ->
                PendingCard(
                    session = session,
                    onApprove = { vm.repository.approveIncoming(session.id) },
                    onDecline = { vm.repository.rejectIncoming(session.id) },
                )
            }
        }
        if (active.isNotEmpty()) {
            item { SectionLabel("Receiving now") }
            items(active, key = { it.id }) { session ->
                IncomingActiveCard(session) { vm.repository.cancelIncoming(session.id) }
            }
        }
        item {
            SectionLabel("Received files")
        }
        item {
            val receiveLabel by produceState(initialValue = "", key1 = settings.receiveTreeUri) {
                value = vm.receiveFolderLabel()
            }
            val destination = when {
                settings.receiveTreeUri != null -> receiveLabel.ifEmpty { "Selected folder" }
                Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q -> "Downloads/FileDrop"
                else -> "Android/data/com.filedrop.app/files/Download/FileDrop"
            }
            val receivePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
                uri?.let(vm::setReceiveTreeUri)
            }
            InfoCard {
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.Folder, contentDescription = null, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text("Receive folder", style = MaterialTheme.typography.titleMedium)
                            Text(
                                destination,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        TextButton(onClick = { receivePicker.launch(null) }) { Text("Change") }
                        TextButton(onClick = { clipboard.setText(AnnotatedString(destination)) }) {
                            Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy folder", modifier = Modifier.size(16.dp))
                        }
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "Files are placed only after SHA-256 verification and are never overwritten. Pick any folder you can write to; received subfolders are recreated inside it.",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        if (finished.isNotEmpty()) {
            item { SectionLabel("Recent incoming") }
            items(finished.take(5), key = { it.id }) { session ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(session.sender, style = MaterialTheme.typography.bodyMedium)
                        Text(
                            "${session.filesTotal} files · ${formatBytes(session.totalBytes)}",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        session.savedTo?.let {
                            Text(
                                "Saved to $it",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }
                    StatusPill(session.status.display)
                }
            }
        }
    }
}

@Composable
private fun PendingCard(
    session: IncomingSessionUi,
    onApprove: () -> Unit,
    onDecline: () -> Unit,
) {
    InfoCard {
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("From ${session.sender}", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "${session.filesTotal} file${if (session.filesTotal == 1) "" else "s"} · ${formatBytes(session.totalBytes)}",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                StatusPill("Approval needed", MaterialTheme.colorScheme.tertiary)
            }
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(onClick = onApprove, modifier = Modifier.weight(1f)) {
                    Icon(Icons.Rounded.Check, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Accept")
                }
                OutlinedButton(onClick = onDecline, modifier = Modifier.weight(1f)) {
                    Icon(Icons.Rounded.Close, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Decline")
                }
            }
        }
    }
}

@Composable
private fun IncomingActiveCard(session: IncomingSessionUi, onCancel: () -> Unit) {
    InfoCard {
        Column {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text("From ${session.sender}", style = MaterialTheme.typography.titleMedium)
                    Text(
                        session.currentFile ?: "Preparing",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                StatusPill(session.status.display)
            }
            Spacer(Modifier.height(12.dp))
            TransferProgress(session.receivedBytes, session.totalBytes)
            Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "${session.filesDone} of ${session.filesTotal} files",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = onCancel) { Text("Cancel") }
            }
        }
    }
}

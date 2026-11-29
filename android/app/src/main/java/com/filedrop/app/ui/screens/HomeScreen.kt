package com.filedrop.app.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Send
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.R
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.BrandHeader
import com.filedrop.app.ui.HistoryRow
import com.filedrop.app.ui.PanelShape
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.StatusDot
import com.filedrop.app.ui.TopSpacing

@Composable
fun HomeScreen(
    vm: AppViewModel,
    onSend: () -> Unit,
    onReceive: () -> Unit,
    onTransfers: () -> Unit,
    onOrganizer: () -> Unit,
) {
    val status by vm.repository.serverStatus.collectAsStateWithLifecycle()
    val pairing by vm.repository.pairingInfo.collectAsStateWithLifecycle()
    val history by vm.repository.historyEntries.collectAsStateWithLifecycle()
    val paired by vm.repository.paired.collectAsStateWithLifecycle()
    val outgoing by vm.repository.outgoing.collectAsStateWithLifecycle()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = androidx.compose.foundation.layout.PaddingValues(
            start = 20.dp,
            end = 20.dp,
            top = TopSpacing,
            bottom = 32.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        item { BrandHeader() }
        item {
            Text(
                "Move anything.\nBetween anyone.",
                style = MaterialTheme.typography.displaySmall,
            )
        }
        item {
            Image(
                painter = painterResource(R.drawable.filedrop_hero),
                contentDescription = "Two devices exchanging files securely",
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(150.dp)
                    .clip(RoundedCornerShape(20.dp)),
            )
        }
        item {
            Card(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(onClick = onReceive),
                shape = PanelShape,
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
            ) {
                Column(modifier = Modifier.padding(20.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        StatusDot(status.running)
                        Spacer(Modifier.width(8.dp))
                        Text(
                            if (status.running) "Receiver online" else "Receiver offline",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            "port ${status.port}",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Spacer(Modifier.height(16.dp))
                    if (status.running) {
                        Text(
                            "PAIRING CODE",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            pairing.code.toCharArray().joinToString(" "),
                            style = MaterialTheme.typography.headlineMedium,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Spacer(Modifier.height(10.dp))
                        Text(
                            paired?.let { "Paired with ${it.device.name}" }
                                ?: "Show the QR code or share this code on the other device.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    } else {
                        Text(status.message, style = MaterialTheme.typography.bodyMedium)
                    }
                }
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ActionTile(
                    title = "Send",
                    subtitle = if (paired != null) "To ${paired?.device?.name}" else "Pair a device",
                    icon = Icons.Rounded.Send,
                    onClick = onSend,
                    modifier = Modifier.weight(1f),
                )
                ActionTile(
                    title = "Receive",
                    subtitle = "QR or code",
                    icon = Icons.Rounded.Download,
                    onClick = onReceive,
                    modifier = Modifier.weight(1f),
                )
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                ActionTile(
                    title = "Transfers",
                    subtitle = outgoing.firstOrNull { !it.phase.terminal }?.phase?.display ?: "Queue & history",
                    icon = Icons.Rounded.History,
                    onClick = onTransfers,
                    modifier = Modifier.weight(1f),
                )
                ActionTile(
                    title = "Organize",
                    subtitle = "Tidy Downloads",
                    icon = Icons.Rounded.FolderOpen,
                    onClick = onOrganizer,
                    modifier = Modifier.weight(1f),
                )
            }
        }
        item {
            SectionLabel("Recent activity")
        }
        if (history.isEmpty()) {
            item {
                Text(
                    "No transfers yet. Pair a device and send your first file.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            items(history.takeLast(4).reversed(), key = { it.id }) { entry ->
                HistoryRow(entry)
            }
        }
        item {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    Icons.Rounded.Lock,
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    "Encrypted, pinned HTTPS · SHA-256 verified · no cloud",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun ActionTile(
    title: String,
    subtitle: String,
    icon: ImageVector,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(
        modifier = modifier.clickable(onClick = onClick),
        shape = PanelShape,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier
                    .size(36.dp)
                    .then(Modifier),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                androidx.compose.foundation.layout.Box(
                    modifier = Modifier
                        .size(34.dp)
                        .then(Modifier),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                }
            }
            Spacer(Modifier.height(12.dp))
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(
                subtitle,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
    }
}

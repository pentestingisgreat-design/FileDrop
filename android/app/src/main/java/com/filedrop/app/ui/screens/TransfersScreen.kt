package com.filedrop.app.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.History
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.core.SessionState
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.EmptyPanel
import com.filedrop.app.ui.HistoryRow
import com.filedrop.app.ui.ScreenHeader
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.StatusPill
import com.filedrop.app.ui.TopSpacing
import com.filedrop.app.ui.TransferProgress

@Composable
fun TransfersScreen(vm: AppViewModel) {
    val outgoing by vm.repository.outgoing.collectAsStateWithLifecycle()
    val incoming by vm.repository.incoming.collectAsStateWithLifecycle()
    val history by vm.repository.historyEntries.collectAsStateWithLifecycle()

    val activeOut = outgoing.filter { !it.phase.terminal }
    val activeIn = incoming.filter { it.status != SessionState.PENDING && !it.status.terminal }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = TopSpacing, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item { ScreenHeader("Transfers", "Queue, progress, and every completed transfer.") }
        item { SectionLabel("Active") }
        if (activeOut.isEmpty() && activeIn.isEmpty()) {
            item {
                Text(
                    "No transfers running.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        items(activeOut, key = { it.id }) { transfer ->
            OutgoingCard(transfer) { vm.repository.cancelOutgoing(transfer.id) }
        }
        items(activeIn, key = { it.id }) { session ->
            androidx.compose.material3.Card(
                modifier = Modifier.fillMaxWidth(),
                shape = com.filedrop.app.ui.PanelShape,
                colors = androidx.compose.material3.CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.surfaceContainer,
                ),
            ) {
                androidx.compose.foundation.layout.Column(
                    modifier = Modifier.padding(18.dp),
                ) {
                    androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically) {
                        androidx.compose.foundation.layout.Column(
                            modifier = Modifier.weight(1f),
                        ) {
                            Text("From ${session.sender}", style = MaterialTheme.typography.titleMedium)
                            Text(
                                session.currentFile ?: "Receiving",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        StatusPill(session.status.display)
                    }
                    androidx.compose.foundation.layout.Spacer(Modifier.size(12.dp))
                    TransferProgress(session.receivedBytes, session.totalBytes)
                    androidx.compose.foundation.layout.Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "${session.filesDone} of ${session.filesTotal} files",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                        androidx.compose.material3.TextButton(
                            onClick = { vm.repository.cancelIncoming(session.id) },
                        ) { Text("Cancel") }
                    }
                }
            }
        }
        item { SectionLabel("History") }
        if (history.isEmpty()) {
            item {
                EmptyPanel(
                    icon = Icons.Rounded.History,
                    title = "Nothing here yet",
                    body = "Completed and failed transfers appear here with their peer, file count, size, and time.",
                )
            }
        } else {
            items(history.asReversed(), key = { it.id }) { entry ->
                HistoryRow(entry)
            }
        }
    }
}

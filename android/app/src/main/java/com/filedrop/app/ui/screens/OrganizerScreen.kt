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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.DriveFileMove
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Undo
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.filedrop.app.core.formatBytes
import com.filedrop.app.organizer.Category
import com.filedrop.app.organizer.OrganizerEngine
import com.filedrop.app.organizer.OrganizerFile
import com.filedrop.app.ui.AppViewModel
import com.filedrop.app.ui.EmptyPanel
import com.filedrop.app.ui.FileRow
import com.filedrop.app.ui.InfoCard
import com.filedrop.app.ui.ScreenHeader
import com.filedrop.app.ui.SectionLabel
import com.filedrop.app.ui.TopSpacing

@Composable
fun OrganizerScreen(vm: AppViewModel, onBack: () -> Unit) {
    val state by vm.organizer.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        uri?.let { vm.organizer.chooseTree(it, context) }
    }
    var confirm by remember { mutableStateOf(false) }
    val plan = state.plan

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = TopSpacing, bottom = 32.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            ScreenHeader(
                "Organizer",
                "Preview every move before it happens.",
                trailing = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.Rounded.ArrowBack, contentDescription = "Back")
                    }
                },
            )
        }
        item {
            InfoCard {
                Column {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Rounded.FolderOpen, contentDescription = null)
                        Spacer(Modifier.width(10.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                state.treeName ?: "Choose a folder",
                                style = MaterialTheme.typography.titleMedium,
                            )
                            Text(
                                state.treeUri ?: "Use Android's folder picker. FileDrop only sees the folder you grant.",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 2,
                            )
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedButton(
                            onClick = { picker.launch(null) },
                            modifier = Modifier.weight(1f),
                        ) { Text("Choose folder") }
                        Button(
                            onClick = vm.organizer::scan,
                            modifier = Modifier.weight(1f),
                            enabled = state.treeUri != null && !state.scanning && !state.executing,
                        ) {
                            if (state.scanning) {
                                CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                            } else {
                                Icon(Icons.Rounded.Search, contentDescription = null, modifier = Modifier.size(16.dp))
                                Spacer(Modifier.width(6.dp))
                                Text("Scan")
                            }
                        }
                    }
                }
            }
        }
        state.error?.let { error ->
            item { Text(error, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
        }
        state.message?.let { message ->
            item { Text(message, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium) }
        }
        if (state.executing) {
            item {
                val total = plan?.files?.size?.coerceAtLeast(1) ?: 1
                val fraction = (state.progress.toFloat() / total).coerceIn(0f, 1f)
                Column {
                    LinearProgressIndicator(
                        progress = { fraction },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        "Moving ${state.progress} of ${plan?.files?.size ?: 0} files…",
                        style = MaterialTheme.typography.labelSmall,
                    )
                }
            }
        }
        if (plan == null && state.treeUri != null && !state.scanning && !state.executing) {
            item {
                EmptyPanel(
                    icon = Icons.Rounded.Search,
                    title = "Ready to preview",
                    body = "Tap Scan to list files directly inside this folder and propose categories.",
                )
            }
        }
        plan?.let { p ->
            item { SectionLabel("Proposed organization") }
            item {
                InfoCard {
                    Column {
                        Text(
                            "${p.files.size} files · ${formatBytes(p.totalBytes)}",
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Spacer(Modifier.height(8.dp))
                        if (p.files.isEmpty()) {
                            Text(
                                "This folder has no files at the top level. Nothing will be moved.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Category.entries.forEach { category ->
                            val count = p.groups[category] ?: 0
                            if (count > 0) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(vertical = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(category.label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                                    Text(
                                        "$count file${if (count == 1) "" else "s"} → ${category.label}/",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                        if (p.largeFiles.isNotEmpty()) {
                            Spacer(Modifier.height(10.dp))
                            HorizontalDivider()
                            Spacer(Modifier.height(10.dp))
                            Text("Large files (>100 MiB)", style = MaterialTheme.typography.titleMedium)
                            p.largeFiles.take(8).forEach {
                                FileRow(it.name, OrganizerEngine.describe(it), Icons.Rounded.DriveFileMove, formatBytes(it.size))
                            }
                        }
                    }
                }
            }
            item {
                Button(
                    onClick = { confirm = true },
                    enabled = p.files.isNotEmpty() && !state.executing,
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(50.dp),
                ) {
                    Icon(Icons.Rounded.DriveFileMove, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text("Preview & move ${p.files.size} files")
                }
            }
            item { SectionLabel("Files") }
            items(p.files, key = { it.uri.toString() }) { file ->
                FileRow(
                    name = file.name,
                    detail = "${file.category.label} · ${formatBytes(file.size)}",
                    icon = Icons.Rounded.DriveFileMove,
                    trailing = "→ ${file.category.label}/",
                )
            }
        }
        item {
            OutlinedButton(
                onClick = vm.organizer::undo,
                enabled = state.undoAvailable > 0 && !state.executing,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(Icons.Rounded.Undo, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text("Undo last move (${state.undoAvailable} files)")
            }
        }
        item {
            Text(
                "Only files directly inside the chosen folder are moved. Existing files are never overwritten — duplicates receive a numbered name. Undo restores the last batch it can safely reverse.",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }

    if (confirm && plan != null) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("Move ${plan.files.size} files?") },
            text = {
                Text("FileDrop will create category folders inside “${plan.rootName}” and move the listed files. You can undo this batch. No files will be deleted.")
            },
            confirmButton = {
                Button(
                    onClick = {
                        confirm = false
                        vm.organizer.execute()
                    },
                ) { Text("Move files") }
            },
            dismissButton = {
                TextButton(onClick = { confirm = false }) { Text("Cancel") }
            },
        )
    }
}

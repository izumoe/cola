package dev.cola.mobile

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File

data class ColaSettingsState(
    val themeMode: String = "system",
    val compactChannels: Boolean = false,
    val showChannelTopic: Boolean = true,
    val hapticsEnabled: Boolean = true,
    val defaultFormattingToolbar: Boolean = false,
    val animateGifs: Boolean = true,
)

private const val PREFS_NAME = "cola_settings"
private const val KEY_THEME_MODE = "theme_mode"
private const val KEY_COMPACT_CHANNELS = "compact_channels"
private const val KEY_SHOW_TOPIC = "show_channel_topic"
private const val KEY_HAPTICS = "haptics_enabled"
private const val KEY_DEFAULT_TOOLBAR = "default_formatting_toolbar"
private const val KEY_ANIMATE_GIFS = "animate_gifs"

fun loadColaSettings(context: Context): ColaSettingsState {
    val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    return ColaSettingsState(
        themeMode = prefs.getString(KEY_THEME_MODE, "system") ?: "system",
        compactChannels = prefs.getBoolean(KEY_COMPACT_CHANNELS, false),
        showChannelTopic = prefs.getBoolean(KEY_SHOW_TOPIC, true),
        hapticsEnabled = prefs.getBoolean(KEY_HAPTICS, true),
        defaultFormattingToolbar = prefs.getBoolean(KEY_DEFAULT_TOOLBAR, false),
        animateGifs = prefs.getBoolean(KEY_ANIMATE_GIFS, true),
    )
}

fun saveColaSettings(context: Context, state: ColaSettingsState) {
    context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        .edit()
        .putString(KEY_THEME_MODE, state.themeMode)
        .putBoolean(KEY_COMPACT_CHANNELS, state.compactChannels)
        .putBoolean(KEY_SHOW_TOPIC, state.showChannelTopic)
        .putBoolean(KEY_HAPTICS, state.hapticsEnabled)
        .putBoolean(KEY_DEFAULT_TOOLBAR, state.defaultFormattingToolbar)
        .putBoolean(KEY_ANIMATE_GIFS, state.animateGifs)
        .apply()
}

private fun dirSizeBytes(dir: File): Long {
    if (!dir.exists()) return 0L
    if (dir.isFile) return dir.length()
    return dir.listFiles()?.sumOf { dirSizeBytes(it) } ?: 0L
}

private fun formatBytes(bytes: Long): String {
    return when {
        bytes < 1024L -> "$bytes B"
        bytes < 1024L * 1024L -> "${bytes / 1024L} KB"
        else -> String.format("%.1f MB", bytes / (1024.0 * 1024.0))
    }
}

@Composable
fun SettingsSheetContent(
    snapshot: ViewSnapshot,
    settings: ColaSettingsState,
    onUpdateSettings: (ColaSettingsState) -> Unit,
    onThemeModeChanged: (String) -> Unit,
    onRefreshChannel: () -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val mediaCacheDir = remember(context) { File(context.filesDir, "media_cache") }
    val uploadsCacheDir = remember(context) { File(context.cacheDir, "cola_uploads") }
    var cacheBytes by remember {
        mutableLongStateOf(dirSizeBytes(mediaCacheDir) + dirSizeBytes(uploadsCacheDir))
    }

    val themeOptions = listOf("system" to "System", "dark" to "Dark", "light" to "Light")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text(
            text = "Settings",
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
        )

        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "Appearance",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )

                SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                    themeOptions.forEachIndexed { idx, (mode, label) ->
                        SegmentedButton(
                            selected = settings.themeMode == mode,
                            onClick = {
                                val next = settings.copy(themeMode = mode)
                                onUpdateSettings(next)
                                onThemeModeChanged(mode)
                            },
                            shape = SegmentedButtonDefaults.itemShape(idx, themeOptions.size),
                        ) {
                            Text(label)
                        }
                    }
                }

                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))

                SettingToggleRow(
                    title = "Compact channel list",
                    checked = settings.compactChannels,
                    onCheckedChange = { onUpdateSettings(settings.copy(compactChannels = it)) },
                )
                SettingToggleRow(
                    title = "Show channel topic in header",
                    checked = settings.showChannelTopic,
                    onCheckedChange = { onUpdateSettings(settings.copy(showChannelTopic = it)) },
                )
                SettingToggleRow(
                    title = "Animate GIFs",
                    checked = settings.animateGifs,
                    onCheckedChange = { onUpdateSettings(settings.copy(animateGifs = it)) },
                )
                SettingToggleRow(
                    title = "Expand formatting toolbar by default",
                    checked = settings.defaultFormattingToolbar,
                    onCheckedChange = { onUpdateSettings(settings.copy(defaultFormattingToolbar = it)) },
                )
            }
        }

        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Behavior",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                SettingToggleRow(
                    title = "Haptic feedback",
                    checked = settings.hapticsEnabled,
                    onCheckedChange = { onUpdateSettings(settings.copy(hapticsEnabled = it)) },
                )
            }
        }

        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Diagnostics & storage",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                val statusLabel = when (snapshot.connectionStatus) {
                    ConnectionStatus.CONNECTED -> "Connected"
                    ConnectionStatus.SYNCING -> "Syncing"
                    ConnectionStatus.OFFLINE -> "Offline"
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("Connection", style = MaterialTheme.typography.bodyMedium)
                    Text(
                        statusLabel,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("Media cache", style = MaterialTheme.typography.bodyMedium)
                    Text(
                        formatBytes(cacheBytes),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedButton(
                        onClick = {
                            onRefreshChannel()
                            onDismiss()
                        },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text("Refresh channel")
                    }
                    OutlinedButton(
                        onClick = {
                            mediaCacheDir.deleteRecursively()
                            uploadsCacheDir.deleteRecursively()
                            cacheBytes = 0L
                        },
                        colors = ButtonDefaults.outlinedButtonColors(
                            contentColor = MaterialTheme.colorScheme.error,
                        ),
                        modifier = Modifier.weight(1f),
                    ) {
                        Text("Clear cache")
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(12.dp))
    }
}

@Composable
private fun SettingToggleRow(
    title: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.weight(1f),
        )
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
        )
    }
}

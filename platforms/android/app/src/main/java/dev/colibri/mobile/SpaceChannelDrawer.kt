package dev.colibri.mobile

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Discord-style two-column mobile navigation drawer:
 * - Left rail: circular/squircle Space icons with active left indicator pill.
 * - Right pane: active Space header, `# text` / `🔊 voice` channels, and bottom user bar.
 */
@Composable
fun SpaceChannelDrawer(
    snapshot: ViewSnapshot,
    onSelectSpace: (String) -> Unit,
    onSelectChannel: (String, String) -> Unit,
    onOpenAccount: () -> Unit,
) {
    val railBg = if (snapshot.isDark) Color(0xFF111214) else Color(0xFFE3E5E8)
    val paneBg = if (snapshot.isDark) Color(0xFF1E1F22) else Color(0xFFF2F3F5)
    val userBarBg = if (snapshot.isDark) Color(0xFF232428) else Color(0xFFEBEDEF)
    val activeRowBg = if (snapshot.isDark) Color(0xFF35373C) else Color(0xFFDDE0E5)
    val primaryText = if (snapshot.isDark) Color(0xFFF2F3F5) else Color(0xFF060607)
    val mutedText = if (snapshot.isDark) Color(0xFF949BA4) else Color(0xFF5C626A)

    ModalDrawerSheet(
        drawerContainerColor = paneBg,
        modifier = Modifier.width(332.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight()
                .systemBarsPadding(),
        ) {
            // Left Space Rail
            Column(
                modifier = Modifier
                    .width(70.dp)
                    .fillMaxHeight()
                    .background(railBg)
                    .padding(vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (snapshot.spaces.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .size(46.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .background(Color(0xFF5865F2)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("C", color = Color.White, fontWeight = FontWeight.Bold, fontSize = 20.sp)
                    }
                } else {
                    snapshot.spaces.forEach { space ->
                        val isActive = space.id == snapshot.activeSpaceId
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(4.dp)
                                    .height(if (isActive) 34.dp else 0.dp)
                                    .clip(RoundedCornerShape(topEnd = 4.dp, bottomEnd = 4.dp))
                                    .background(primaryText),
                            )
                            Spacer(modifier = Modifier.weight(1f))
                            ColibriAvatar(
                                displayName = space.name,
                                initials = space.initials.ifEmpty { "S" },
                                avatarUrl = space.iconUrl,
                                localPath = space.iconLocalPath,
                                shape = RoundedCornerShape(if (isActive) 15.dp else 24.dp),
                                backgroundColor = if (isActive) {
                                    Color(0xFF5865F2)
                                } else {
                                    Color(0xFF000000 or space.accentColor)
                                },
                                fontSize = 16.sp,
                                modifier = Modifier
                                    .size(48.dp)
                                    .clickable { onSelectSpace(space.id) },
                            )
                            Spacer(modifier = Modifier.weight(1f))
                        }
                    }
                }
            }

            // Right Channel List + User Bar
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .background(paneBg),
            ) {
                Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp)) {
                    Text(
                        text = snapshot.spaceName,
                        color = primaryText,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val activeSpace = snapshot.spaces.find { it.id == snapshot.activeSpaceId }
                    Text(
                        text = if (snapshot.auth.status == AuthStatus.Demo) {
                            "Demo Mode · ${activeSpace?.memberCount ?: 0} members"
                        } else {
                            "${activeSpace?.memberCount ?: 0} members"
                        },
                        color = mutedText,
                        style = MaterialTheme.typography.labelSmall,
                    )
                }

                HorizontalDivider(color = primaryText.copy(alpha = 0.08f))

                LazyColumn(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    val textChannels = snapshot.channels.filter { it.kind == ChannelKindModel.TEXT }
                    val voiceChannels = snapshot.channels.filter { it.kind == ChannelKindModel.VOICE }

                    if (textChannels.isNotEmpty()) {
                        item {
                            Text(
                                text = "TEXT CHANNELS",
                                color = mutedText,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                            )
                        }
                        items(textChannels, key = { it.id }) { ch ->
                            val selected = ch.id == snapshot.activeChannelId
                            ChannelRow(
                                iconRes = R.drawable.ic_phosphor_hash,
                                name = ch.name,
                                selected = selected,
                                activeRowBg = activeRowBg,
                                primaryText = primaryText,
                                mutedText = mutedText,
                                onClick = { onSelectChannel(ch.spaceId, ch.id) },
                            )
                        }
                    }

                    if (voiceChannels.isNotEmpty()) {
                        item {
                            Spacer(modifier = Modifier.height(10.dp))
                            Text(
                                text = "VOICE CHANNELS",
                                color = mutedText,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 6.dp),
                            )
                        }
                        items(voiceChannels, key = { it.id }) { ch ->
                            val selected = ch.id == snapshot.activeChannelId
                            ChannelRow(
                                iconRes = R.drawable.ic_phosphor_speaker_high,
                                name = ch.name,
                                selected = selected,
                                activeRowBg = activeRowBg,
                                primaryText = primaryText,
                                mutedText = mutedText,
                                onClick = { onSelectChannel(ch.spaceId, ch.id) },
                            )
                        }
                    }
                }

                // Bottom Discord-style User Profile Bar
                Surface(
                    color = userBarBg,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(onClick = onOpenAccount),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(modifier = Modifier.size(36.dp)) {
                            ColibriAvatar(
                                displayName = snapshot.auth.displayName ?: "Account",
                                initials = avatarInitialsFromName(snapshot.auth.displayName ?: "U"),
                                avatarUrl = snapshot.auth.avatarUrl,
                                localPath = snapshot.auth.avatarLocalPath,
                                shape = CircleShape,
                                backgroundColor = Color(0xFF5865F2),
                                fontSize = 13.sp,
                                modifier = Modifier.size(34.dp),
                            )
                            Box(
                                modifier = Modifier
                                    .size(12.dp)
                                    .align(Alignment.BottomEnd)
                                    .clip(CircleShape)
                                    .background(userBarBg)
                                    .padding(2.dp)
                                    .clip(CircleShape)
                                    .background(presenceColor(snapshot.auth.onlineState)),
                            )
                        }
                        Spacer(modifier = Modifier.width(10.dp))
                        val customStatus = listOf(
                            snapshot.auth.statusEmoji.trim(),
                            snapshot.auth.statusText.trim(),
                        ).filter { it.isNotEmpty() }.joinToString(" ")
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = snapshot.auth.displayName ?: "Account",
                                color = primaryText,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = customStatus.ifEmpty {
                                    snapshot.auth.handle?.let { "@$it" } ?: "Tap for settings"
                                },
                                color = mutedText,
                                fontSize = 11.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_gear_six),
                            contentDescription = "Account settings",
                            tint = mutedText,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ChannelRow(
    @DrawableRes iconRes: Int,
    name: String,
    selected: Boolean,
    activeRowBg: Color,
    primaryText: Color,
    mutedText: Color,
    onClick: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) activeRowBg else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 9.dp),
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = null,
            tint = if (selected) primaryText else mutedText,
            modifier = Modifier.size(17.dp),
        )
        Spacer(modifier = Modifier.width(10.dp))
        Text(
            text = name,
            color = if (selected) primaryText else mutedText,
            fontSize = 15.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

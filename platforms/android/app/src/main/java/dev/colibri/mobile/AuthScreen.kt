package dev.colibri.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val DiscordBlurple = Color(0xFF5865F2)
private val DiscordDarkBg = Color(0xFF1E1F22)
private val DiscordCard = Color(0xFF2B2D31)
private val DiscordInput = Color(0xFF1E1F22)
private val DiscordText = Color(0xFFF2F3F5)
private val DiscordMuted = Color(0xFF949BA4)

/**
 * Discord-inspired native Material 3 ATProto Sign-In screen.
 *
 * Supports:
 * - **ATProto OAuth** (PAR + PKCE S256 + ES256 DPoP via Chrome Custom Tab)
 * - **App Password** (`com.atproto.server.createSession` with optional PDS override)
 * - **Demo Space** fallback for instant UI exploration
 */
@Composable
fun AuthScreen(
    auth: AuthSnapshot,
    onEvent: (HostEvent) -> Unit,
    initialUseAppPassword: Boolean = false,
    initialHandle: String = "",
) {
    var useAppPassword by rememberSaveable { mutableStateOf(initialUseAppPassword) }
    var handle by rememberSaveable { mutableStateOf(initialHandle) }
    var appPassword by rememberSaveable { mutableStateOf("") }
    var showPassword by rememberSaveable { mutableStateOf(false) }
    var pdsOverride by rememberSaveable { mutableStateOf("") }
    var appViewUrl by rememberSaveable { mutableStateOf(auth.appviewUrl) }
    var showAdvanced by rememberSaveable { mutableStateOf(false) }

    val signingInStage = (auth.status as? AuthStatus.SigningIn)?.stage
    val isBusy = signingInStage != null

    val textFieldColors = OutlinedTextFieldDefaults.colors(
        focusedBorderColor = DiscordBlurple,
        unfocusedBorderColor = Color(0xFF3F4147),
        focusedContainerColor = DiscordInput,
        unfocusedContainerColor = DiscordInput,
        focusedTextColor = DiscordText,
        unfocusedTextColor = DiscordText,
        cursorColor = DiscordBlurple,
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    colors = listOf(Color(0xFF23275A), DiscordDarkBg, Color(0xFF111214)),
                ),
            )
            .systemBarsPadding()
            .imePadding(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            // Colibri emblem
            Box(
                modifier = Modifier
                    .size(64.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(DiscordBlurple),
                contentAlignment = Alignment.Center,
            ) {
                Text("C", fontSize = 32.sp, fontWeight = FontWeight.ExtraBold, color = Color.White)
            }

            Spacer(modifier = Modifier.height(16.dp))

            Text(
                text = "Welcome back!",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = DiscordText,
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = "Sign in to Colibri with your AT Protocol account",
                style = MaterialTheme.typography.bodyMedium,
                color = DiscordMuted,
                textAlign = TextAlign.Center,
            )

            Spacer(modifier = Modifier.height(22.dp))

            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(20.dp),
                color = DiscordCard,
                border = BorderStroke(1.dp, Color(0xFF3A3D45)),
                shadowElevation = 8.dp,
            ) {
                Column(
                    modifier = Modifier.padding(18.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    // Mode toggle pills
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color(0xFF1E1F22))
                            .padding(4.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        AuthModeTab(
                            title = "ATProto OAuth",
                            selected = !useAppPassword,
                            onClick = { useAppPassword = false },
                            modifier = Modifier.weight(1f),
                        )
                        AuthModeTab(
                            title = "App Password",
                            selected = useAppPassword,
                            onClick = { useAppPassword = true },
                            modifier = Modifier.weight(1f),
                        )
                    }

                    Text(
                        text = if (useAppPassword) "HANDLE OR DID" else "ATPROTO HANDLE OR PDS URL",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Bold,
                        color = DiscordMuted,
                    )
                    OutlinedTextField(
                        value = handle,
                        onValueChange = { handle = it },
                        enabled = !isBusy,
                        singleLine = true,
                        placeholder = {
                            Text("alice.bsky.social", color = DiscordMuted.copy(alpha = 0.7f))
                        },
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                        colors = textFieldColors,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    )

                    if (!useAppPassword) {
                        val chipColors = FilterChipDefaults.filterChipColors(
                            containerColor = Color(0xFF1E1F22),
                            labelColor = DiscordText.copy(alpha = 0.9f),
                            selectedContainerColor = DiscordBlurple,
                            selectedLabelColor = Color.White,
                        )
                        val chipBorder = FilterChipDefaults.filterChipBorder(
                            enabled = !isBusy,
                            selected = false,
                            borderColor = Color(0xFF4E5058),
                            selectedBorderColor = DiscordBlurple,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterChip(
                                selected = handle == "https://bsky.social",
                                onClick = { handle = "https://bsky.social" },
                                label = { Text("bsky.social") },
                                colors = chipColors,
                                border = chipBorder,
                            )
                            FilterChip(
                                selected = handle == "https://colibri.social",
                                onClick = { handle = "https://colibri.social" },
                                label = { Text("colibri.social") },
                                colors = chipColors,
                                border = chipBorder,
                            )
                        }
                    }

                    AnimatedVisibility(visible = useAppPassword) {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(
                                text = "APP PASSWORD",
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = FontWeight.Bold,
                                color = DiscordMuted,
                            )
                            OutlinedTextField(
                                value = appPassword,
                                onValueChange = { appPassword = it },
                                enabled = !isBusy,
                                singleLine = true,
                                placeholder = {
                                    Text("xxxx-xxxx-xxxx-xxxx", color = DiscordMuted.copy(alpha = 0.7f))
                                },
                                visualTransformation = if (showPassword) {
                                    VisualTransformation.None
                                } else {
                                    PasswordVisualTransformation()
                                },
                                trailingIcon = {
                                    IconButton(onClick = { showPassword = !showPassword }) {
                                        Icon(
                                            painter = painterResource(
                                                if (showPassword) R.drawable.ic_phosphor_eye_slash else R.drawable.ic_phosphor_eye,
                                            ),
                                            contentDescription = if (showPassword) "Hide password" else "Show password",
                                            tint = DiscordMuted,
                                            modifier = Modifier.size(18.dp),
                                        )
                                    }
                                },
                                colors = textFieldColors,
                                shape = RoundedCornerShape(12.dp),
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Text(
                                text = "Create an App Password in Bluesky Settings → Privacy & Security → App Passwords.",
                                style = MaterialTheme.typography.bodySmall,
                                color = DiscordMuted,
                            )
                        }
                    }

                    TextButton(
                        onClick = { showAdvanced = !showAdvanced },
                        modifier = Modifier.align(Alignment.Start),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(
                                painter = painterResource(
                                    if (showAdvanced) R.drawable.ic_phosphor_caret_down else R.drawable.ic_phosphor_caret_right,
                                ),
                                contentDescription = null,
                                tint = Color(0xFF9AA4FF),
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = if (showAdvanced) "Hide server settings" else "Server & AppView settings",
                                color = Color(0xFF9AA4FF),
                                fontSize = 13.sp,
                            )
                        }
                    }

                    AnimatedVisibility(visible = showAdvanced) {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            OutlinedTextField(
                                value = appViewUrl,
                                onValueChange = { appViewUrl = it },
                                enabled = !isBusy,
                                singleLine = true,
                                label = { Text("Colibri AppView URL") },
                                colors = textFieldColors,
                                shape = RoundedCornerShape(12.dp),
                                modifier = Modifier.fillMaxWidth(),
                            )
                            if (useAppPassword) {
                                OutlinedTextField(
                                    value = pdsOverride,
                                    onValueChange = { pdsOverride = it },
                                    enabled = !isBusy,
                                    singleLine = true,
                                    label = { Text("PDS URL override (optional)") },
                                    placeholder = { Text("Auto-resolved from DID") },
                                    colors = textFieldColors,
                                    shape = RoundedCornerShape(12.dp),
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                    }

                    auth.error?.let { err ->
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = Color(0xFFED4245).copy(alpha = 0.16f),
                            border = BorderStroke(1.dp, Color(0xFFED4245).copy(alpha = 0.6f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = err,
                                color = Color(0xFFFFB4B6),
                                style = MaterialTheme.typography.bodySmall,
                                modifier = Modifier.padding(10.dp),
                            )
                        }
                    }

                    Button(
                        onClick = {
                            if (useAppPassword) {
                                onEvent(
                                    HostEvent.LoginWithAppPassword(
                                        identifier = handle.trim(),
                                        appPassword = appPassword.trim(),
                                        pdsUrl = pdsOverride.trim().ifEmpty { null },
                                        appviewUrl = appViewUrl.trim(),
                                    ),
                                )
                            } else {
                                onEvent(
                                    HostEvent.StartOAuthLogin(
                                        handle = handle.trim(),
                                        appviewUrl = appViewUrl.trim(),
                                    ),
                                )
                            }
                        },
                        enabled = !isBusy && handle.isNotBlank() && (!useAppPassword || appPassword.isNotBlank()),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = DiscordBlurple,
                            contentColor = Color.White,
                            disabledContainerColor = DiscordBlurple.copy(alpha = 0.45f),
                            disabledContentColor = Color.White.copy(alpha = 0.72f),
                        ),
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(48.dp),
                    ) {
                        if (isBusy) {
                            CircularProgressIndicator(
                                color = Color.White,
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(modifier = Modifier.width(10.dp))
                            Text(signingInStage ?: "Signing in…", fontSize = 14.sp)
                        } else {
                            Text(
                                text = if (useAppPassword) "Sign in with App Password" else "Continue with ATProto",
                                fontWeight = FontWeight.SemiBold,
                                fontSize = 15.sp,
                            )
                        }
                    }

                    if (isBusy) {
                        TextButton(
                            onClick = { onEvent(HostEvent.AuthCancelled) },
                            modifier = Modifier.align(Alignment.CenterHorizontally),
                        ) {
                            Text("Cancel", color = DiscordMuted)
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            OutlinedButton(
                onClick = { onEvent(HostEvent.EnterDemoMode) },
                enabled = !isBusy,
                border = BorderStroke(1.dp, Color(0xFF4E5058)),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(46.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(Color(0xFF57F287)),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text("Explore Demo Space", color = DiscordText, fontWeight = FontWeight.Medium)
            }
        }
    }
}

@Composable
private fun AuthModeTab(
    title: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = RoundedCornerShape(9.dp),
        color = if (selected) Color(0xFF35373C) else Color.Transparent,
        modifier = modifier
            .clip(RoundedCornerShape(9.dp))
            .clickable(onClick = onClick),
    ) {
        Text(
            text = title,
            color = if (selected) DiscordText else DiscordMuted,
            fontSize = 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(vertical = 9.dp),
        )
    }
}

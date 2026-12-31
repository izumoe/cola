package dev.cola.mobile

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

/**
 * Native Material 3 (Monet-aware) ATProto Sign-In screen.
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
    val colorScheme = MaterialTheme.colorScheme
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
        focusedBorderColor = colorScheme.primary,
        unfocusedBorderColor = colorScheme.outlineVariant,
        focusedContainerColor = colorScheme.surfaceContainerLow,
        unfocusedContainerColor = colorScheme.surfaceContainerLow,
        focusedTextColor = colorScheme.onSurface,
        unfocusedTextColor = colorScheme.onSurface,
        cursorColor = colorScheme.primary,
    )

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    colors = listOf(
                        colorScheme.primaryContainer.copy(alpha = 0.45f),
                        colorScheme.background,
                        colorScheme.surfaceContainerLowest,
                    ),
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
            // Cola emblem
            Box(
                modifier = Modifier
                    .size(64.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(colorScheme.primary),
                contentAlignment = Alignment.Center,
            ) {
                Text("C", fontSize = 32.sp, fontWeight = FontWeight.ExtraBold, color = colorScheme.onPrimary)
            }

            Spacer(modifier = Modifier.height(16.dp))

            Text(
                text = "Welcome back!",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = colorScheme.onSurface,
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = "Sign in to Cola with your AT Protocol account",
                style = MaterialTheme.typography.bodyMedium,
                color = colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )

            Spacer(modifier = Modifier.height(22.dp))

            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(20.dp),
                color = colorScheme.surfaceContainer,
                border = BorderStroke(1.dp, colorScheme.outlineVariant),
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
                            .background(colorScheme.surfaceContainerLowest)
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
                        color = colorScheme.onSurfaceVariant,
                    )
                    OutlinedTextField(
                        value = handle,
                        onValueChange = { handle = it },
                        enabled = !isBusy,
                        singleLine = true,
                        placeholder = {
                            Text("alice.bsky.social", color = colorScheme.onSurfaceVariant.copy(alpha = 0.7f))
                        },
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                        colors = textFieldColors,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    )

                    if (!useAppPassword) {
                        val chipColors = FilterChipDefaults.filterChipColors(
                            containerColor = colorScheme.surfaceContainerLow,
                            labelColor = colorScheme.onSurface.copy(alpha = 0.9f),
                            selectedContainerColor = colorScheme.primary,
                            selectedLabelColor = colorScheme.onPrimary,
                        )
                        val chipBorder = FilterChipDefaults.filterChipBorder(
                            enabled = !isBusy,
                            selected = false,
                            borderColor = colorScheme.outlineVariant,
                            selectedBorderColor = colorScheme.primary,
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
                                color = colorScheme.onSurfaceVariant,
                            )
                            OutlinedTextField(
                                value = appPassword,
                                onValueChange = { appPassword = it },
                                enabled = !isBusy,
                                singleLine = true,
                                placeholder = {
                                    Text("xxxx-xxxx-xxxx-xxxx", color = colorScheme.onSurfaceVariant.copy(alpha = 0.7f))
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
                                            tint = colorScheme.onSurfaceVariant,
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
                                color = colorScheme.onSurfaceVariant,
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
                                tint = colorScheme.primary,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = if (showAdvanced) "Hide server settings" else "Server & AppView settings",
                                color = colorScheme.primary,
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
                            color = colorScheme.errorContainer,
                            border = BorderStroke(1.dp, colorScheme.error.copy(alpha = 0.6f)),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = err,
                                color = colorScheme.onErrorContainer,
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
                            containerColor = colorScheme.primary,
                            contentColor = colorScheme.onPrimary,
                            disabledContainerColor = colorScheme.primary.copy(alpha = 0.45f),
                            disabledContentColor = colorScheme.onPrimary.copy(alpha = 0.72f),
                        ),
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(48.dp),
                    ) {
                        if (isBusy) {
                            CircularProgressIndicator(
                                color = colorScheme.onPrimary,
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
                            Text("Cancel", color = colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            OutlinedButton(
                onClick = { onEvent(HostEvent.EnterDemoMode) },
                enabled = !isBusy,
                border = BorderStroke(1.dp, colorScheme.outlineVariant),
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(46.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(colorScheme.tertiary),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text("Explore Demo Space", color = colorScheme.onSurface, fontWeight = FontWeight.Medium)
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
    val colorScheme = MaterialTheme.colorScheme
    Surface(
        shape = RoundedCornerShape(9.dp),
        color = if (selected) colorScheme.secondaryContainer else Color.Transparent,
        modifier = modifier
            .clip(RoundedCornerShape(9.dp))
            .clickable(onClick = onClick),
    ) {
        Text(
            text = title,
            color = if (selected) colorScheme.onSecondaryContainer else colorScheme.onSurfaceVariant,
            fontSize = 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(vertical = 9.dp),
        )
    }
}

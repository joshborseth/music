package app.music.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.network.AuthCheckResult
import app.music.android.network.ServerConfig
import app.music.android.network.SignInResult
import app.music.android.ui.components.JoshifyLogoMark
import app.music.android.ui.theme.JoshifyColors
import kotlinx.coroutines.launch

@Composable
fun SignInScreen(
    container: AppContainer,
    initialMessage: String?,
) {
    val savedOrigin by container.serverConfig.origin.collectAsState()
    var origin by remember(savedOrigin) { mutableStateOf(savedOrigin) }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var showPassword by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember(initialMessage) { mutableStateOf(initialMessage) }
    val scope = rememberCoroutineScope()

    fun submitSignIn() {
        if (busy) return
        if (username.isBlank() || password.isBlank()) {
            error = "Enter your username and password."
            return
        }
        busy = true
        error = null
        scope.launch {
            val result = container.signIn(origin, username, password)
            busy = false
            when (result) {
                is SignInResult.Success -> Unit
                is SignInResult.WrongPassword -> error = "Wrong username or password."
                is SignInResult.TooManyTries -> error = "Too many attempts. Try again in a few minutes."
                is SignInResult.Failed -> error = result.message
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(JoshifyColors.Background)
            .statusBarsPadding()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.height(24.dp))
        JoshifyLogoMark(modifier = Modifier.size(64.dp))
        Spacer(Modifier.height(14.dp))
        Text(
            text = "Joshify",
            style = MaterialTheme.typography.displaySmall,
            color = JoshifyColors.TextPrimary,
        )
        Text(
            text = "Sign in to your music server",
            style = MaterialTheme.typography.bodyMedium,
            color = JoshifyColors.TextSecondary,
        )

        Spacer(Modifier.height(28.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val presets = listOf(
                "Public" to ServerConfig.DEFAULT_PUBLIC_ORIGIN,
                "Home Wi-Fi" to ServerConfig.DEFAULT_LAN_ORIGIN,
            )
            presets.forEach { (label, url) ->
                val selected = origin.trimEnd('/') == url
                FilterChip(
                    selected = selected,
                    onClick = { origin = url; error = null },
                    label = { Text(label) },
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = JoshifyColors.Primary.copy(alpha = 0.2f),
                        selectedLabelColor = JoshifyColors.PrimaryLight,
                    ),
                )
            }
        }

        Spacer(Modifier.height(10.dp))

        val fieldColors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = JoshifyColors.Primary,
            unfocusedBorderColor = JoshifyColors.Border,
            focusedContainerColor = JoshifyColors.Surface,
            unfocusedContainerColor = JoshifyColors.Surface,
            focusedTextColor = JoshifyColors.TextPrimary,
            unfocusedTextColor = JoshifyColors.TextPrimary,
        )

        OutlinedTextField(
            value = origin,
            onValueChange = { origin = it },
            label = { Text("Server address") },
            singleLine = true,
            shape = RoundedCornerShape(14.dp),
            colors = fieldColors,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
            modifier = Modifier.fillMaxWidth(),
        )

        Spacer(Modifier.height(12.dp))

        OutlinedTextField(
            value = username,
            onValueChange = { username = it; error = null },
            label = { Text("Username") },
            singleLine = true,
            shape = RoundedCornerShape(14.dp),
            colors = fieldColors,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
            modifier = Modifier.fillMaxWidth(),
        )

        Spacer(Modifier.height(12.dp))

        OutlinedTextField(
            value = password,
            onValueChange = { password = it; error = null },
            label = { Text("Password") },
            singleLine = true,
            shape = RoundedCornerShape(14.dp),
            colors = fieldColors,
            visualTransformation = if (showPassword) VisualTransformation.None else PasswordVisualTransformation(),
            trailingIcon = {
                IconButton(onClick = { showPassword = !showPassword }) {
                    Icon(
                        imageVector = if (showPassword) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                        contentDescription = "Toggle password",
                        tint = JoshifyColors.TextSecondary,
                    )
                }
            },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { submitSignIn() }),
            modifier = Modifier.fillMaxWidth(),
        )

        if (!error.isNullOrBlank()) {
            Spacer(Modifier.height(12.dp))
            Text(
                text = error!!,
                color = JoshifyColors.Destructive,
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        Spacer(Modifier.height(20.dp))

        Button(
            onClick = { submitSignIn() },
            enabled = !busy,
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = JoshifyColors.Primary,
                contentColor = JoshifyColors.OnPrimary,
            ),
            modifier = Modifier
                .fillMaxWidth()
                .height(52.dp),
        ) {
            if (busy) {
                CircularProgressIndicator(
                    color = JoshifyColors.OnPrimary,
                    strokeWidth = 2.dp,
                    modifier = Modifier.size(22.dp),
                )
            } else {
                Text("Sign In", fontWeight = FontWeight.Bold)
            }
        }

        Spacer(Modifier.height(12.dp))

        OutlinedButton(
            onClick = {
                if (busy) return@OutlinedButton
                busy = true
                error = null
                scope.launch {
                    val check = container.continueAsGuest(origin)
                    busy = false
                    when (check) {
                        is AuthCheckResult.Ready -> Unit
                        is AuthCheckResult.NeedsSignIn -> error = "This server address requires signing in."
                        is AuthCheckResult.Unreachable -> error = check.message
                    }
                }
            },
            enabled = !busy,
            shape = RoundedCornerShape(14.dp),
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp),
        ) {
            Text("Continue without signing in (Home Wi-Fi)", color = JoshifyColors.TextPrimary)
        }
    }
}

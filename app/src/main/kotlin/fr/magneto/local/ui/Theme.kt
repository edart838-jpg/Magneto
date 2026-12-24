package fr.magneto.local.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object Tone {
    val Green = Color(0xFF016B50)
    val Mint = Color(0xFF6FDDB9)
    val Card = Color(0xFF111614)
    val Raised = Color(0xFF1A211E)
    val Line = Color(0xFF28302D)
    val Off = Color(0xFF3A4440)
    val Text = Color(0xFFF2F5F3)
    val Soft = Color(0xFFC3CCC8)
    val Muted = Color(0xFFA3AEA9)
    val Active = Color(0xFF123A2F)
    val Flag = Color(0xFFF0D27A)
    /** Une couleur par voix, distinctes aussi en luminosité. */
    private val voices = listOf(Mint, Color(0xFF9DBDFF), Flag, Color(0xFFE3A6E0), Color(0xFFF2F5F3), Color(0xFF7FB7C9))
    fun voice(n: Int) = voices[n % voices.size]
}

@Composable
fun MagnetoTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Tone.Mint, onPrimary = Color.Black, primaryContainer = Tone.Green, onPrimaryContainer = Color.White,
            background = Color.Black, onBackground = Tone.Text, surface = Color.Black, onSurface = Tone.Text,
            surfaceVariant = Tone.Raised, onSurfaceVariant = Tone.Soft, surfaceContainerHigh = Tone.Raised, outline = Tone.Off,
        ),
        content = content,
    )
}

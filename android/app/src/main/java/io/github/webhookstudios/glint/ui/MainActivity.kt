package io.github.webhookstudios.glint.ui

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen

class MainActivity : ComponentActivity() {
    private var state: AppState? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT), SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT))
        // With the three-button bar Android paints a white backing behind it; Glint's own bars sit
        // under it in the theme's colors, with the buttons tinted to match, so the backing isn't needed.
        window.isNavigationBarContrastEnforced = false
        setContent {
            val scope = rememberCoroutineScope()
            val s = remember { AppState(applicationContext, scope).also { state = it } }
            DisposableEffect(s) {
                s.watch()
                onDispose { s.unwatch() }
            }
            LaunchedEffect(s) {
                s.reload()
                handle(intent)
            }
            GlintTheme(s.settings) { App(s) }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    override fun onResume() {
        super.onResume()
        // The person may have changed what Glint can see in Android's settings.
        state?.reload()
    }

    private fun handle(intent: Intent?) {
        val s = state ?: return
        val uri = intent?.data ?: return
        if (intent.action != Intent.ACTION_VIEW && intent.action != Intent.ACTION_EDIT) return
        s.open(Screen.Outside(uri, intent.type, edit = intent.action == Intent.ACTION_EDIT))
        intent.data = null
    }
}

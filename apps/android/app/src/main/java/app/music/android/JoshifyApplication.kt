package app.music.android

import android.app.Application
import app.music.android.controller.AppContainer

class JoshifyApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
    }
}

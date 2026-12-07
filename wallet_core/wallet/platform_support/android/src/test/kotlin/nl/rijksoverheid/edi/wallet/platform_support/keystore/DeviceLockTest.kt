package nl.rijksoverheid.edi.wallet.platform_support.keystore

import android.app.KeyguardManager
import android.content.Context
import io.mockk.every
import io.mockk.mockk
import nl.rijksoverheid.edi.wallet.platform_support.keystore.encryption.EncryptionKeyBridge
import org.junit.Assert.assertThrows
import org.junit.Test
import uniffi.platform_support.KeyStoreException

class DeviceLockTest {
    @Test
    fun `accessing an encryption key while locked returns DeviceLocked`() {
        val keyguard = mockk<KeyguardManager> { every { isKeyguardLocked } returns true }
        val context = mockk<Context> { every { getSystemService(Context.KEYGUARD_SERVICE) } returns keyguard }
        val bridge = mockk<EncryptionKeyBridge>()
        every { bridge.context } returns context
        every { bridge.getOrCreateKey(any()) } answers { callOriginal() }

        assertThrows(KeyStoreException.DeviceLocked::class.java) { bridge.getOrCreateKey("test") }
    }
}

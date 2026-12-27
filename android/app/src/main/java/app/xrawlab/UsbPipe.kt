package app.xrawlab

import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import android.util.Log

private const val FUJIFILM = 0x04CB

/** Des transferts plus gros (512 Ko) font échouer la lecture sur le Pixel 9 Pro. */
private const val CHUNK = 16 * 1024
private const val TAG = "XRawLab"

/** Le développement d'une photo peut faire patienter l'appareil. */
private const val TIMEOUT = 30_000

/** Les deux canaux « bulk » de l'appareil, lus et écrits par le code Rust. */
class UsbPipe private constructor(
    private val connection: UsbDeviceConnection,
    private val claimed: UsbInterface,
    private val input: UsbEndpoint,
    private val output: UsbEndpoint,
) {
    private val buffer = ByteArray(CHUNK)
    private var sending = ""

    @Suppress("unused") // Appelée par le code Rust.
    fun write(data: ByteArray): Boolean {
        // Le code de la commande, pour le journal en cas d'échec.
        if (data.size in 12..32 && data[4].toInt() == 1) sending = "%02x%02x".format(data[7], data[6])
        var at = 0
        while (at < data.size) {
            val sent = connection.bulkTransfer(output, data, at, minOf(data.size - at, CHUNK), TIMEOUT)
            if (sent <= 0) {
                Log.w(TAG, "write failed: $sent at $at of ${data.size}")
                return false
            }
            at += sent
        }
        // Un envoi qui remplit exactement ses paquets se termine par un paquet vide.
        if (data.size % output.maxPacketSize == 0) connection.bulkTransfer(output, data, 0, 0, TIMEOUT)
        return true
    }

    @Suppress("unused") // Appelée par le code Rust.
    fun read(): ByteArray? {
        val got = connection.bulkTransfer(input, buffer, buffer.size, TIMEOUT)
        if (got < 0) Log.w(TAG, "read failed after command $sending, device status %04x".format(status()))
        return if (got < 0) null else buffer.copyOf(got)
    }

    /** L'état que l'appareil annonce (requête PTP « Get Device Status »), -1 s'il se tait. */
    private fun status(): Int {
        val answer = ByteArray(32)
        val got = connection.controlTransfer(0xA1, 0x67, 0, claimed.id, answer, answer.size, 1000)
        return if (got < 4) -1 else (answer[2].toInt() and 0xFF) or ((answer[3].toInt() and 0xFF) shl 8)
    }

    /** Remet la liaison à zéro : une tentative interrompue peut laisser l'appareil bloqué. */
    private fun reset() {
        // « Device Reset », puis le déblocage des deux canaux.
        val done = connection.controlTransfer(0x21, 0x66, 0, claimed.id, null, 0, 1000)
        val cleared = listOf(input, output).map { connection.controlTransfer(0x02, 0x01, 0, it.address, null, 0, 1000) }
        var now = status()
        var tries = 0
        while (now != 0x2001 && tries++ < 20) {
            Thread.sleep(100)
            now = status()
        }
        if (now != 0x2001) Log.w(TAG, "reset: $done, halt cleared: $cleared, status: %04x".format(now))
    }

    fun close() {
        connection.releaseInterface(claimed)
        connection.close()
    }

    companion object {
        fun camera(manager: UsbManager): UsbDevice? = manager.deviceList.values.firstOrNull { it.vendorId == FUJIFILM }

        /** À appeler une fois l'autorisation accordée. */
        fun open(manager: UsbManager, device: UsbDevice): UsbPipe? {
            val interfaces = (0 until device.interfaceCount).map { device.getInterface(it) }
                .sortedByDescending { it.interfaceClass == UsbConstants.USB_CLASS_STILL_IMAGE }
            for (candidate in interfaces) {
                val bulk = (0 until candidate.endpointCount).map { candidate.getEndpoint(it) }
                    .filter { it.type == UsbConstants.USB_ENDPOINT_XFER_BULK }
                val input = bulk.firstOrNull { it.direction == UsbConstants.USB_DIR_IN } ?: continue
                val output = bulk.firstOrNull { it.direction == UsbConstants.USB_DIR_OUT } ?: continue
                val connection = manager.openDevice(device) ?: return null
                // « true » : le reprendre à Android s'il l'a ouvert comme un lecteur de photos.
                if (connection.claimInterface(candidate, true)) return UsbPipe(connection, candidate, input, output).also { it.reset() }
                connection.close()
            }
            return null
        }
    }
}

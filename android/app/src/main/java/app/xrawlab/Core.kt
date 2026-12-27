package app.xrawlab

import org.json.JSONObject

/** Le code partagé avec l'application Mac : une demande en JSON, une réponse en JSON. */
object Core {
    init {
        System.loadLibrary("xrawcore")
    }

    private external fun call(pipe: UsbPipe?, request: String): String

    fun ask(cmd: String, pipe: UsbPipe? = null, fill: JSONObject.() -> Unit = {}): Any? {
        val request = JSONObject().put("cmd", cmd).apply(fill)
        val answer = JSONObject(call(pipe, request.toString()))
        if (answer.has("error")) throw RuntimeException(answer.getString("error"))
        return answer.opt("ok").takeIf { it != JSONObject.NULL }
    }
}

package app.music.android.protocol

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.JsonDecoder
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

/**
 * Non-null wrapper representing Effect's `Schema.Option<T>` wire format:
 * - `EffectOption(null)` <-> `{"_tag":"None"}`
 * - `EffectOption(v)` <-> `{"_tag":"Some","value":<T>}`
 *
 * Wrapping in a non-null type ensures `kotlinx.serialization` always invokes
 * [EffectOptionSerializer] during encoding instead of short-circuiting to JSON `null`.
 */
@Serializable(with = EffectOptionSerializer::class)
data class EffectOption<out T : Any>(val value: T? = null) {
    val isSome: Boolean get() = value != null
    val isNone: Boolean get() = value == null

    companion object {
        fun <T : Any> none(): EffectOption<T> = EffectOption(null)
        fun <T : Any> some(value: T): EffectOption<T> = EffectOption(value)
        fun <T : Any> of(value: T?): EffectOption<T> = EffectOption(value)
    }
}

class EffectOptionSerializer<T : Any>(
    private val valueSerializer: KSerializer<T>,
) : KSerializer<EffectOption<T>> {
    override val descriptor: SerialDescriptor = JsonObject.serializer().descriptor

    override fun serialize(encoder: Encoder, value: EffectOption<T>) {
        val jsonEncoder = encoder as? JsonEncoder
            ?: throw SerializationException("EffectOptionSerializer requires JSON encoding")
        val inner = value.value
        val element = if (inner == null) {
            buildJsonObject { put("_tag", JsonPrimitive("None")) }
        } else {
            buildJsonObject {
                put("_tag", JsonPrimitive("Some"))
                put("value", jsonEncoder.json.encodeToJsonElement(valueSerializer, inner))
            }
        }
        jsonEncoder.encodeJsonElement(element)
    }

    override fun deserialize(decoder: Decoder): EffectOption<T> {
        val jsonDecoder = decoder as? JsonDecoder
            ?: throw SerializationException("EffectOptionSerializer requires JSON decoding")
        val obj = jsonDecoder.decodeJsonElement().jsonObject
        return when (val tag = obj["_tag"]?.jsonPrimitive?.content) {
            "None" -> EffectOption.none()
            "Some" -> {
                val raw = obj["value"]
                    ?: throw SerializationException("Missing 'value' in Effect Option.Some")
                EffectOption.some(jsonDecoder.json.decodeFromJsonElement(valueSerializer, raw))
            }
            else -> throw SerializationException("Unexpected Effect Option _tag: $tag")
        }
    }
}

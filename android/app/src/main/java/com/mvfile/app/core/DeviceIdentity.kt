package com.mvfile.app.core

import android.content.Context
import android.util.Log
import org.bouncycastle.asn1.x500.X500Name
import org.bouncycastle.asn1.x509.BasicConstraints
import org.bouncycastle.asn1.x509.ExtendedKeyUsage
import org.bouncycastle.asn1.x509.Extension
import org.bouncycastle.asn1.x509.GeneralName
import org.bouncycastle.asn1.x509.GeneralNames
import org.bouncycastle.asn1.x509.KeyPurposeId
import org.bouncycastle.asn1.x509.KeyUsage
import org.bouncycastle.cert.jcajce.JcaX509CertificateConverter
import org.bouncycastle.cert.jcajce.JcaX509v3CertificateBuilder
import org.bouncycastle.jce.provider.BouncyCastleProvider
import org.bouncycastle.operator.jcajce.JcaContentSignerBuilder
import java.io.File
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.SecureRandom
import java.security.Security
import java.security.cert.X509Certificate
import java.util.Base64
import java.util.Date
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext

/**
 * Per-install TLS identity. The PKCS#12 container lives in app-private storage
 * with a random password; the certificate fingerprint is published for pinning.
 */
class DeviceIdentity(context: Context) {
    // The preferences file and key alias keep their pre-rename names on
    // purpose: they locate the existing key material, so renaming them would
    // lose the certificate that installed peers have pinned.
    private val prefs = context.getSharedPreferences("filedrop_identity", Context.MODE_PRIVATE)
    private val keyAlias = "filedrop"
    private val keyStore: KeyStore
    private val password: CharArray
    val certificate: X509Certificate
    val fingerprint: String
    val deviceId: String

    init {
        Security.addProvider(provider)
        val file = File(context.filesDir, "identity.p12")
        var pass = prefs.getString("password", null)
        if (pass == null) {
            val bytes = ByteArray(24)
            SecureRandom().nextBytes(bytes)
            pass = Base64.getEncoder().encodeToString(bytes)
            prefs.edit().putString("password", pass).apply()
        }
        password = pass.toCharArray()
        val store = KeyStore.getInstance("PKCS12")
        if (file.isFile) {
            file.inputStream().use { store.load(it, password) }
        } else {
            val generated = generate()
            store.load(null, password)
            store.setKeyEntry(keyAlias, generated.first.private, password, arrayOf(generated.second))
            file.outputStream().use { store.store(it, password) }
        }
        keyStore = store
        certificate = keyStore.getCertificate(keyAlias) as X509Certificate
        fingerprint = sha256Hex(certificate.encoded)
        deviceId = prefs.getString("device_id", null) ?: java.util.UUID.randomUUID().toString().also {
            prefs.edit().putString("device_id", it).apply()
        }
        Log.i("MvFileIdentity", "device=$deviceId fingerprint=$fingerprint")
    }

    fun sslContext(): SSLContext {
        val kmf = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
        kmf.init(keyStore, password)
        return SSLContext.getInstance("TLS").apply {
            init(kmf.keyManagers, null, SecureRandom())
        }
    }

    private fun generate(): Pair<java.security.KeyPair, X509Certificate> {
        val generator = KeyPairGenerator.getInstance("RSA")
        generator.initialize(2048)
        val keyPair = generator.generateKeyPair()
        val now = System.currentTimeMillis()
        val notBefore = Date(now - 24L * 60 * 60 * 1000)
        val notAfter = Date(now + 10L * 365 * 24 * 60 * 60 * 1000)
        val subject = X500Name("CN=mvFile Android")
        val serial = BigInteger(80, SecureRandom()).abs()
        val builder = JcaX509v3CertificateBuilder(
            subject,
            serial,
            notBefore,
            notAfter,
            subject,
            keyPair.public,
        )
        builder.addExtension(Extension.basicConstraints, true, BasicConstraints(false))
        builder.addExtension(
            Extension.keyUsage,
            true,
            KeyUsage(KeyUsage.digitalSignature or KeyUsage.keyEncipherment),
        )
        builder.addExtension(
            Extension.extendedKeyUsage,
            false,
            ExtendedKeyUsage(KeyPurposeId.id_kp_serverAuth),
        )
        builder.addExtension(
            Extension.subjectAlternativeName,
            false,
            GeneralNames(
                arrayOf(
                    GeneralName(GeneralName.dNSName, "mvfile.local"),
                    GeneralName(GeneralName.iPAddress, "127.0.0.1"),
                ),
            ),
        )
        val signer = JcaContentSignerBuilder("SHA256withRSA")
            .setProvider(provider)
            .build(keyPair.private)
        val certificate = JcaX509CertificateConverter()
            .setProvider(provider)
            .getCertificate(builder.build(signer))
        certificate.checkValidity()
        return keyPair to certificate
    }

    companion object {
        // Android ships a cut-down provider also named "BC". Passing this exact
        // instance avoids resolving the platform provider instead.
        private val provider = BouncyCastleProvider()
    }
}
